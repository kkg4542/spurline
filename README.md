# Spurline

A drop-target yard for macOS. Drag files onto a tile and the action runs: copy, move, convert, upload, merge PDFs, fix Korean filenames, zip for Windows.

macOS용 드롭 타깃 앱이에요. 파일을 타일에 끌어다 놓으면 복사, 이동, 변환, 업로드, PDF 병합, 한글 파일명 고치기, Windows용 압축이 바로 실행돼요.

![Spurline in Korean, light](docs/screenshot-ko.png)

## Features / 기능

- **Yards / 야드**: grids of folders, apps and actions, grouped into coloured lines (Files, Upload, Images, Apps, System). You can keep several yards and switch between them.
- **Siding / 대기선**: holds files and text between drags.
- **Actions / 액션**:
  - Files: copy, move, trash, rename, copy path, Merge PDFs
  - Korean helpers: Fix Korean Filenames (NFD → NFC), Zip for Windows (UTF-8 or CP949 names, no `.DS_Store`)
  - Images: resize, convert, metadata, Tinify
  - Uploads: Amazon S3, SFTP, Imgur, ImgBB, Short.io and other URL shorteners
  - Other: AirDrop, Shortcuts, AppleScript, script bundles
- **Language / 언어**: Korean or English, following your macOS language. To override it, set `SPURLINE_LANG=ko` or `SPURLINE_LANG=en`.
- **Opening the yard / 열기**: from the menu-bar item or the global shortcut ⌃⌥D (change it in Settings → Shortcut). 메뉴 막대 항목이나 ⌃⌥D로 열어요. 설정 → 단축키에서 바꿀 수 있어요.
- **Keys / 키**: API keys and passwords are stored in the macOS Keychain.

![Spurline in English, dark](docs/screenshot-en-dark.png)

## Build / 빌드

Requires macOS and a Rust toolchain.

```bash
cargo build --release
./scripts/bundle.sh
```

`bundle.sh` creates `dist/Spurline.app`, ad-hoc signed. Drag it into `/Applications` to install. Because the build is not notarized, the first launch may need right-click → Open.

`bundle.sh`는 `dist/Spurline.app`을 만들어요. `/Applications`로 끌어 옮기면 설치돼요. 공증되지 않은 빌드라 처음 실행할 때는 우클릭 → 열기가 필요할 수 있어요.

Run the tests with `cargo test`.

## Status / 상태

A personal tool, shared as is. Issues and pull requests are welcome, but there is no support schedule.

개인용으로 만든 도구를 그대로 공개해요. 이슈와 PR은 환영하지만 정기적인 지원은 약속하지 않아요.

## License

[MIT](LICENSE)
