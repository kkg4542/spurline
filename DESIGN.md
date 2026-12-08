# Spurline design

Direction: **line signage**. The yard reads like a transit sign system. Actions are grouped into lines by what they do, each line has one colour, and every action is a flat circle with a two-letter code. Mode: Operate. The user glances, drops, and forgets the window.

Source of the direction: `.impeccable/decision/brief.md` (seed `seed:b1b9f73a8cdc3ffc`). Approved mockups are `v-d.html` and `v-d-dark.html` in the same folder. All colours live in code as `Pal`, `LIGHT` and `DARK` in `src/main.rs`.

## Palette

| Token | Light | Dark |
|---|---|---|
| Ground | #F3F2EE | #121211 |
| Sign (top/bottom bands) | #141414 | #2B2B29, 1 px edge #3A3A37 |
| Ink | #1B1B1A | #ECEBE7 |
| Name text (secondary) | #5E5D59 | #A9A7A1 |
| Muted | #9A9893 | from `DARK` |
| Rule | #D9D7D1 | from `DARK` |
| Folder fallback | #7FB2E5 | #5C8FC4 |

**Line colours.** There are never more than five, one per family:

| Line | Light | Dark | Members |
|---|---|---|---|
| Files | #1F8A4C | #2FA563 | copy, move, trash, save text, rename, copy path, Merge PDFs, Fix Korean Filenames, Zip for Windows |
| Upload | #1D4FA8 | #3A6FD0 | Imgur, S3, SFTP, Shorten URL, Short.io, ImgBB |
| Images | #E2562B | #F06A3F | resize, convert, metadata, Tinify |
| Apps | #7A4FB0 | #9469CC | open app/file/URL, shortcut, note, script, AppleScript, install |
| System | #4A4945 | #5E5D58 | AirDrop, and the Siding tile |

## Type
- **Fonts:** System SF for text, and Helvetica Neue Medium for bold, because egui can't pick weights from the SF variable font. Apple SD Gothic Neo (Regular and SemiBold) is the fallback for Korean.
- **Sizes:**

| Element | Size |
|---|---|
| Tile names | 12 pt, max 2 lines, then "…" |
| Section labels | 13 pt bold |
| Yard switcher | 16 pt bold |
| Bullet codes | 18 pt semibold, white |

- **Case and numerals:** sentence case everywhere. Tabular numerals are wanted but egui can't turn them on; this is a known gap.

## Layout
- **Top band:** solid sign colour, 48 pt tall. Yard switcher on the left; Siding count pill and a drawn gear on the right.
- **Sections:** a bold label, the line-colour dot and an item count, over a 1 px rule. Sections are not bands. Empty sections are hidden.
- **Tiles:** columns are 104 pt. Bullets and real macOS icons are 52 pt at the default icon size and scale with the setting.
- **Bottom band:** solid, 52 pt tall. Message on the left, a 4 pt progress line and a percentage on the right.
- **Window height:** capped at the screen height minus 120. The window ends after the last full row, and the rest scrolls.

## States
- **Drop target:** only the tile under a drag gets a ring, made of a 3 pt ground-colour gap and a 2 pt ink ring, fading in over 150 ms. Nothing else uses the ring.
- **Hover:** the name turns ink-coloured.
- **Not set up:** an action with a missing key draws as a 2 px muted outline ring with muted letters, and "· no key" / "· 키 없음" after its name.

## Never
- Gloss, gradients, shadows or glow.
- Emoji as interface icons.
- More than five line colours.
- Uppercase tracked labels.

## Language
The UI follows the macOS language: Korean if the first preferred language starts with `ko`, English otherwise. `SPURLINE_LANG=ko|en` overrides it. Korean copy uses 해요체.

| English | Korean |
|---|---|
| Yard | 야드 |
| Siding | 대기선 |
| Line | 노선 |

## Raster provenance
Folder and app icons are drawn at runtime from macOS (`NSWorkspace`). The app icon is generated from code in the repo (see `assets/`).
