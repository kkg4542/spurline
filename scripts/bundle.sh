#!/bin/sh
# Builds dist/Spurline.app (release binary, Info.plist, icon) and signs it ad hoc.
# Install: drag dist/Spurline.app into /Applications or ~/Applications.
set -eu
cd "$(dirname "$0")/.."

cargo build --release

APP=dist/Spurline.app
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/spurline "$APP/Contents/MacOS/spurline"

[ -f assets/icon.png ] || python3 assets/make_icon.py assets/icon.png
ICONSET=$(mktemp -d "${TMPDIR:-/tmp}/spurline.XXXXXX")/Spurline.iconset
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) assets/icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Spurline.icns"

# LSUIElement false: the app keeps its Dock icon next to the menu bar item, as when run unbundled.
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>Spurline</string>
	<key>CFBundleDisplayName</key><string>Spurline</string>
	<key>CFBundleIdentifier</key><string>local.spurline</string>
	<key>CFBundleExecutable</key><string>spurline</string>
	<key>CFBundleIconFile</key><string>Spurline</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
	<key>CFBundleShortVersionString</key><string>$VERSION</string>
	<key>CFBundleVersion</key><string>$VERSION</string>
	<key>CFBundleDevelopmentRegion</key><string>en</string>
	<key>CFBundleLocalizations</key><array><string>en</string><string>ko</string></array>
	<key>LSUIElement</key><false/>
	<key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$APP/Contents/Info.plist" >/dev/null

xattr -cr "$APP" # Finder/provenance attributes make codesign refuse the bundle
codesign --force --deep -s - "$APP"
codesign -v "$APP"
echo "Built $APP ($VERSION)"
