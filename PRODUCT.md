# Product

<!-- impeccable:product-schema 1 -->

## Platform

macos

(Native macOS desktop app; not one of the schema's web/ios/android/adaptive values.)

## Users
The author, on their own Mac: someone who moves, copies, converts and uploads files many times a day and wants a drop target one shortcut or menu-bar click away, often sending files to Windows users. Not sold or distributed (decided 2026-12-07 after market research: free clones of the Korean-filename features and AI automation leave no paid niche).

## Product Purpose
Spurline is a yard of drop targets: drag files onto a folder, app or action tile and the action runs (move/copy, resize or convert images, merge PDFs, upload to S3/SFTP/Imgur/ImgBB, shorten URLs, AirDrop, scripts). The Siding holds files temporarily between drags. Success is a drop that finishes without the user thinking about the window.

## Positioning
A personal tool. Korean and English UI following the macOS language, with Korean-specific actions (fix NFD filenames, Windows-safe zips). Name, terms, icons and look are its own and do not imitate any other drop-target app.

## Operating Context
Opened from the menu bar or a global shortcut, used for a few seconds mid-drag, then dismissed. Lives beside Finder and other apps, often while a drag is in progress.

## Capabilities and Constraints
- Yards with sections (Folders and apps, then action lines), a special row (Siding, Add to Yard), adjustable icon size, several yards with a switcher.
- UI language follows macOS: Korean or English.
- Per-action options windows, ordering/confirm dialogs, a status bar for progress and finish messages.
- Built in Rust with egui (eframe). Whether to keep egui is undecided.
- Must support dark mode (including the existing "always use dark mode" setting).
- Must feel like a Mac app: follow macOS conventions and behaviour.

## Brand Commitments
Name: Spurline (스퍼라인), a spur line branching off the main track. Chosen over Railyard, which an existing Mac app already uses. Terms: Yard (야드) = a grid of targets, Siding (대기선) = temporary holding shelf, Line (노선) = a coloured group of actions. No logo exists yet. A web and App Store search found no app with this name; USPTO/KIPRIS have not been checked directly.

## Evidence on Hand
Behaviour notes are kept locally and are not published. No users, testimonials or brand assets exist; none may be invented.

## Product Principles
1. The drop is the product: targets are readable and hittable mid-drag, nothing else competes.
2. Familiar to drop-target users, but its own name, words and look.
3. A Mac citizen first: native conventions over custom inventions.
4. Calm until something happens: status and errors appear only when there is something to say.
