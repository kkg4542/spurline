// Spurline: a yard of drop targets (folders, apps, actions) plus the Siding, a holding shelf.
// Behaviour values come from MECHANICS.md / mechanics.json.
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

/// Korean UI when the first macOS preferred language is Korean; `SPURLINE_LANG=ko|en` overrides. Picked once.
fn ko() -> bool {
    static KO: OnceLock<bool> = OnceLock::new();
    *KO.get_or_init(|| match std::env::var("SPURLINE_LANG") {
        Ok(l) => l.starts_with("ko"),
        // Tests compare English messages whatever the Mac's language is.
        Err(_) => !cfg!(test) && system_language().starts_with("ko"),
    })
}

/// The English or the Korean text, by the UI language.
fn tr<T>(en: T, ko_text: T) -> T {
    if ko() { ko_text } else { en }
}

#[cfg(target_os = "macos")]
fn system_language() -> String {
    // SAFETY: plain Foundation getters.
    unsafe { objc2_foundation::NSLocale::preferredLanguages().firstObject().map(|s| s.to_string()).unwrap_or_default() }
}

#[cfg(not(target_os = "macos"))]
fn system_language() -> String {
    String::new()
}

const DEFAULT_ICON_SIZE: f32 = 70.0; // DefaultUserDefaults.plist GridIconSize / grids.grid_size DEFAULT 70.0
const MAX_ICON_SIZE: f32 = 150.0; // SecondaryGridController scaledIconSize 0x100014093: slider top, constant 0x1008c55b0
const COL_GAP: f32 = 15.0; // GridLayout gridWidth 0x1000961c0: (icon + 15) * cols + 45
const GRID_MARGIN: f32 = 45.0; // GridLayout gridWidth 0x1000961c0
const ROW_EXTRA: f32 = 40.0; // GridLayout gridHeight 0x100096258: rows * (icon + 40)
const MIN_GRID_WIDTH: f32 = 370.0; // GridController minGridIconSize 0x1000b5396: iconSizeForGridWidth(370)
const FALLBACK_COLS: usize = 3; // calculateNumColumnsAndRowsExcludingSpecialActions: 0x100035f0b
const MAX_COUNTED_ITEMS: usize = 50; // same function: per-category count capped at 0x32

/// GridColumns numCols: 0x10008adce — how many columns a row of `n` items gets.
fn grid_columns(n: usize) -> usize {
    match n {
        0..=3 => 3,
        4 => 4,
        5..=10 => 5,
        11..=18 => 6,
        19..=28 => 7,
        29..=40 => 8,
        41..=45 => 9,
        _ => 10,
    }
}

/// Columns for a grid: a saved column count wins; otherwise the widest of the special row
/// (Siding + Add to Yard) and each non-empty section, never fewer than 3.
fn columns_for(saved: Option<usize>, special: usize, sections: &[usize]) -> usize {
    if let Some(c) = saved.filter(|c| *c > 0) {
        return c;
    }
    let widest = sections.iter().filter(|n| **n > 0).map(|n| grid_columns((*n).min(MAX_COUNTED_ITEMS))).fold(grid_columns(special), usize::max);
    widest.max(FALLBACK_COLS)
}

/// GridLayout iconSizeForGridWidth: 0x100096205.
fn icon_size_for_width(width: f32, cols: usize) -> f32 {
    ((width - COL_GAP * cols as f32 - GRID_MARGIN) / cols as f32).floor()
}

fn grid_width(icon: f32, cols: usize) -> f32 {
    (icon + COL_GAP) * cols as f32 + GRID_MARGIN
}
const SCREENSHOT_FRAMES: u32 = 120;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
enum Kind {
    Folder { path: PathBuf },
    App { path: PathBuf },
    MoveFiles { dest: PathBuf },
    CopyFiles { dest: PathBuf },
    OpenApplication { app: PathBuf },
    OpenFile { file: PathBuf },
    OpenUrl { url: String },
    MoveToTrash,
    SaveText { dest: PathBuf },
    RenameFiles { dest: PathBuf, move_files: bool, open_after: bool },
    ResizeImages { width: u32, height: u32, format: Option<ImgFormat>, quality: u8, out: Output },
    ConvertImages { format: ImgFormat, quality: u8, out: Output },
    /// metadata_scope (all / "GPS location only") and preserve_color_profile (strings 0x10083c8e0–0x10083c920).
    RemoveImageMetadata { gps_only: bool, keep_icc: bool },
    RunShortcut { name: String },
    CreateNote { folder: String },
    /// Imgur.dzbundle: anonymous upload with your own Client ID.
    Imgur { client_id: String },
    /// Amazon S3.dzbundle: secret key lives in the Keychain under `secret_id`.
    AmazonS3 { server: String, bucket: String, access_key: String, folder: String, root_url: String, secret_id: String },
    /// SFTP Upload (built-in): password lives in the Keychain under `secret_id`.
    SftpUpload { host: String, port: u16, user: String, remote_path: String, root_url: String, key_file: PathBuf, secret_id: String },
    /// Shorten URL.dzbundle (TinyURL): optional API token in the Keychain under `secret_id`.
    ShortenUrl { secret_id: String },
    /// Short.io.dzbundle action.py: `domain` option, API key (Keychain) under `secret_id`.
    ShortIo { domain: String, secret_id: String },
    AirDrop,
    /// A .dzbundle script action (Ruby or Python).
    Script { bundle: PathBuf },
    /// Option schema 0x1001172d0: enclose_paths_in_quotes (option strings 0x10083c5a0–0x10083c8a0).
    CopyPath { quotes: bool },
    /// "The AppleScript source to run" / "Whether the script handles clicks or drags" (same option strings).
    RunAppleScript { source: String, drags: bool },
    /// "Move the source file to the Trash after installing", force_main_applications_folder (0x10083c480).
    InstallApplication { main_folder: bool, trash_source: bool },
    /// ImgBB API key in the Keychain; auto_delete_option 0 never / 1 ask / 2 after `interval` s (default 300, option strings 0x10083c5a0–0x10083c8a0).
    ImgBB { secret_id: String, auto_delete: u8, interval: u32 },
    /// Tinify API key in the Keychain; "Where compressed images are written" (0x10083c870).
    Tinify { secret_id: String, out: Output },
    /// Merge PDFs.dzbundle action.py: `output_folder_option` 0 same folder as the first PDF, 1 ask, 2 chosen folder, 3 Siding (default).
    MergePdfs { out: Output },
    /// Renames dropped items (and everything inside dropped folders) from NFD to NFC names.
    FixKoreanNames,
    /// Zips dropped items with NFC entry names, UTF-8 flagged or CP949, leaving out Mac-only files.
    ZipForWindows { cp949: bool, out: Output },
}

/// ImgBB auto-delete default interval ("…default 300", option strings near 0x10083c640).
const IMGBB_DEFAULT_INTERVAL: u32 = 300;

/// ImgBB auto-delete menu: titles and seconds from the constant array 0x1009d2ba0 (ImgBBViewController displayView 0x100043257).
const IMGBB_INTERVALS: [(&str, &str, u32); 22] = [
    ("After 5 minutes", "5분 후", 300), ("After 15 minutes", "15분 후", 900), ("After 30 minutes", "30분 후", 1800), ("After 1 hour", "1시간 후", 3600),
    ("After 3 hours", "3시간 후", 10800), ("After 6 hours", "6시간 후", 21600), ("After 12 hours", "12시간 후", 43200), ("After 1 day", "1일 후", 86400),
    ("After 2 days", "2일 후", 172800), ("After 3 days", "3일 후", 259200), ("After 4 days", "4일 후", 345600), ("After 5 days", "5일 후", 432000),
    ("After 6 days", "6일 후", 518400), ("After 1 week", "1주 후", 604800), ("After 2 weeks", "2주 후", 1209600), ("After 3 weeks", "3주 후", 1814400),
    ("After 1 month", "1개월 후", 2592000), ("After 2 months", "2개월 후", 5184000), ("After 3 months", "3개월 후", 7776000), ("After 4 months", "4개월 후", 10368000),
    ("After 5 months", "5개월 후", 12960000), ("After 6 months", "6개월 후", 15552000),
];

fn imgbb_interval_title(secs: u32) -> String {
    IMGBB_INTERVALS.iter().find(|(_, _, s)| *s == secs).map_or(tr(format!("After {secs} seconds"), format!("{secs}초 후")), |(en, k, _)| tr(*en, *k).to_string())
}
/// Status message bar height: showStatusMessage: sets it to 0x24 (GridStatusMessageController 0x10002fcd2).
const STATUS_BAR_HEIGHT: f32 = 36.0;

/// Output formats of Resize/Convert Images, in the original's menu order (tags 0..3, table at 0x100a5b2a0).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
enum ImgFormat {
    Jpg,
    Png,
    Tiff,
    Webp,
}

impl ImgFormat {
    const ALL: [ImgFormat; 4] = [ImgFormat::Jpg, ImgFormat::Png, ImgFormat::Tiff, ImgFormat::Webp];
    fn label(self) -> &'static str {
        ["JPG", "PNG", "TIFF", "WEBP"][self as usize]
    }
    fn ext(self) -> &'static str {
        ["jpg", "png", "tiff", "webp"][self as usize]
    }
    /// The quality field shows only for tags 0 and 3 (ConvertImagesViewController outputFormatSelected: 0x100059916).
    fn has_quality(self) -> bool {
        matches!(self, ImgFormat::Jpg | ImgFormat::Webp)
    }
}

/// Where processed images go (output_folder_option; 2 = pre-selected folder, string 0x10083c1f0).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
enum Output {
    SourceFolder,
    Folder(PathBuf),
    DropBar,
    /// Tinify option 1 (TinifyViewController chooseOutputFolderOption: 0x10002c129): pick a folder on every drop.
    Ask,
}

impl Kind {
    fn title(&self) -> &'static str {
        match self {
            Kind::Folder { .. } => tr("Folder", "폴더"),
            Kind::App { .. } => tr("Application", "응용 프로그램"),
            Kind::MoveFiles { .. } => tr("Move Files", "파일 이동"),
            Kind::CopyFiles { .. } => tr("Copy Files", "파일 복사"),
            Kind::OpenApplication { .. } => tr("Open Application", "응용 프로그램 열기"),
            Kind::OpenFile { .. } => tr("Open File", "파일 열기"),
            Kind::OpenUrl { .. } => tr("Open URL", "URL 열기"),
            Kind::MoveToTrash => tr("Move to Trash", "휴지통으로 이동"),
            Kind::SaveText { .. } => tr("Save Text", "텍스트 저장"),
            Kind::RenameFiles { move_files: true, .. } => tr("Rename & Move Files", "이름 바꿔 이동"),
            Kind::RenameFiles { .. } => tr("Rename & Copy Files", "이름 바꿔 복사"),
            Kind::ResizeImages { .. } => tr("Resize Images", "이미지 크기 조절"),
            Kind::ConvertImages { .. } => tr("Convert Images", "이미지 변환"),
            Kind::RemoveImageMetadata { .. } => tr("Remove Image Metadata", "이미지 메타데이터 제거"),
            Kind::RunShortcut { .. } => tr("Run Shortcut", "단축어 실행"),
            Kind::CreateNote { .. } => tr("Create Note", "메모 만들기"),
            Kind::Imgur { .. } => "Imgur",
            Kind::AmazonS3 { .. } => "Amazon S3",
            Kind::SftpUpload { .. } => tr("SFTP Upload", "SFTP 업로드"),
            Kind::ShortenUrl { .. } => tr("Shorten URL", "URL 줄이기"),
            Kind::ShortIo { .. } => "Short.io",
            Kind::AirDrop => "AirDrop",
            Kind::Script { .. } => tr("Custom Action", "사용자 액션"),
            Kind::CopyPath { .. } => tr("Copy Path", "경로 복사"),
            Kind::RunAppleScript { .. } => tr("Run AppleScript", "AppleScript 실행"),
            Kind::InstallApplication { .. } => tr("Install Application", "앱 설치"),
            Kind::ImgBB { .. } => "ImgBB",
            Kind::Tinify { .. } => "Tinify",
            Kind::MergePdfs { .. } => tr("Merge PDFs", "PDF 병합"),
            Kind::FixKoreanNames => tr("Fix Korean Filenames", "한글 파일명 고치기"),
            Kind::ZipForWindows { .. } => tr("Zip for Windows", "Windows용 압축"),
        }
    }
    fn description(&self) -> &'static str {
        match self {
            Kind::MoveFiles { .. } => tr("Moves dropped files to a folder. Hold Option (Alt) while dropping to copy.", "놓은 파일을 폴더로 옮겨요. 놓을 때 Option 키를 누르고 있으면 복사해요."),
            Kind::CopyFiles { .. } => tr("Copies dropped files to a folder.", "놓은 파일을 폴더로 복사해요."),
            Kind::OpenApplication { .. } => tr("Opens dropped files with an application. Click to launch it.", "놓은 파일을 응용 프로그램으로 열어요. 클릭하면 응용 프로그램을 실행해요."),
            Kind::OpenFile { .. } => tr("Opens a chosen file when clicked.", "클릭하면 선택한 파일을 열어요."),
            Kind::OpenUrl { .. } => tr("Opens a web address when clicked.", "클릭하면 웹 주소를 열어요."),
            Kind::MoveToTrash => tr("Moves dropped files to the Trash.", "놓은 파일을 휴지통으로 옮겨요."),
            Kind::SaveText { .. } => tr("Saves typed text as a new text file in a folder.", "입력한 텍스트를 폴더에 새 텍스트 파일로 저장해요."),
            Kind::RenameFiles { move_files: true, .. } => tr("Asks for new names, then moves the dropped files to a folder.", "새 이름을 입력받은 뒤 놓은 파일을 폴더로 옮겨요."),
            Kind::RenameFiles { .. } => tr("Asks for new names, then copies the dropped files to a folder.", "새 이름을 입력받은 뒤 놓은 파일을 폴더로 복사해요."),
            Kind::ResizeImages { .. } => tr("Resizes dropped images to a width and/or height (1–10000 pixels).", "놓은 이미지를 지정한 너비나 높이(1–10000픽셀)로 조절해요."),
            Kind::ConvertImages { .. } => tr("Converts dropped images to JPG, PNG, TIFF or WEBP.", "놓은 이미지를 JPG, PNG, TIFF 또는 WEBP로 변환해요."),
            Kind::RemoveImageMetadata { .. } => tr("Removes all metadata, or only the GPS location, from dropped images.", "놓은 이미지에서 모든 메타데이터나 GPS 위치만 제거해요."),
            Kind::RunShortcut { .. } => tr("Runs a Shortcut with the dropped files. Click to run it alone.", "놓은 파일로 단축어를 실행해요. 클릭하면 파일 없이 실행해요."),
            Kind::CreateNote { .. } => tr("Creates a note in Notes from typed text or dropped files.", "입력한 텍스트나 놓은 파일로 메모 앱에 메모를 만들어요."),
            Kind::Imgur { .. } => tr("Uploads an image to Imgur. The link to the image will be put on the clipboard after the upload completes.", "이미지를 Imgur에 올려요. 업로드가 끝나면 이미지 링크를 클립보드에 넣어요."),
            Kind::AmazonS3 { .. } => tr("Allows you to upload files to an Amazon S3 bucket.", "파일을 Amazon S3 버킷에 올려요."),
            Kind::SftpUpload { .. } => tr("Allows files to be uploaded to a remote SFTP server. If the Option key is held down then files are zipped up before uploading.", "파일을 원격 SFTP 서버에 올려요. Option 키를 누르고 있으면 압축한 뒤 올려요."),
            Kind::ShortenUrl { .. } => tr("Click to shorten the URL on the clipboard with TinyURL, or expand a TinyURL link.", "클릭하면 클립보드의 URL을 TinyURL로 줄이거나, TinyURL 링크를 원래 주소로 풀어요."),
            // action.py "# Description:" (first sentence).
            Kind::ShortIo { .. } => tr("Shortens URLs using the Short.io service.", "Short.io 서비스로 URL을 줄여요."),
            Kind::AirDrop => tr("Allows you to share files via the built-in macOS AirDrop service.", "macOS에 내장된 AirDrop으로 파일을 공유해요."),
            Kind::Script { .. } => tr("Runs a script action bundle (.dzbundle).", "스크립트 액션 번들(.dzbundle)을 실행해요."),
            Kind::CopyPath { .. } => tr("Copies the paths of dropped files to the clipboard.", "놓은 파일의 경로를 클립보드에 복사해요."),
            Kind::RunAppleScript { .. } => tr("Runs an AppleScript when clicked, or with the dropped files.", "클릭하거나 파일을 놓으면 AppleScript를 실행해요."),
            Kind::InstallApplication { .. } => tr("Installs a dropped app (.app, .dmg or .zip) into your Applications folder.", "놓은 앱(.app, .dmg, .zip)을 응용 프로그램 폴더에 설치해요."),
            Kind::ImgBB { .. } => tr("Uploads images to ImgBB and puts the link on the clipboard.", "이미지를 ImgBB에 올리고 링크를 클립보드에 넣어요."),
            Kind::Tinify { .. } => tr("Compresses PNG, JPG and WEBP images with the Tinify (TinyPNG) service.", "Tinify(TinyPNG) 서비스로 PNG, JPG, WEBP 이미지를 압축해요."),
            // action.py "# Description:" (first sentence).
            Kind::MergePdfs { .. } => tr("Merge multiple PDFs into one document.", "여러 PDF를 하나의 문서로 합쳐요."),
            Kind::FixKoreanNames => tr("Fixes Korean filenames that show as separated letters (ㅎㅏㄴㄱㅡㄹ) on Windows and the web. Folders are fixed all the way down.", "Windows나 웹에서 자모가 풀려 보이는(ㅎㅏㄴㄱㅡㄹ) 한글 파일명을 고쳐요. 폴더는 안쪽까지 모두 고쳐요."),
            Kind::ZipForWindows { .. } => tr("Zips the dropped items so Korean names open correctly on Windows. Mac-only files (.DS_Store, __MACOSX) are left out.", "Windows에서 한글 이름이 깨지지 않게 압축해요. Mac 전용 파일(.DS_Store, __MACOSX)은 빼요."),
            _ => "",
        }
    }
    /// Actions offered by the Add to Yard menu, in the original's order.
    fn catalog() -> Vec<Kind> {
        vec![
            Kind::MoveFiles { dest: PathBuf::new() },
            Kind::CopyFiles { dest: PathBuf::new() },
            Kind::OpenApplication { app: PathBuf::new() },
            Kind::OpenFile { file: PathBuf::new() },
            Kind::OpenUrl { url: String::new() },
            Kind::MoveToTrash,
            Kind::SaveText { dest: PathBuf::new() },
            Kind::RenameFiles { dest: PathBuf::new(), move_files: true, open_after: false },
            Kind::RenameFiles { dest: PathBuf::new(), move_files: false, open_after: false },
            Kind::ResizeImages { width: 1024, height: 0, format: None, quality: 100, out: Output::SourceFolder },
            Kind::ConvertImages { format: ImgFormat::Jpg, quality: 100, out: Output::SourceFolder },
            Kind::RemoveImageMetadata { gps_only: false, keep_icc: true },
            Kind::RunShortcut { name: String::new() },
            Kind::CreateNote { folder: tr("Notes", "메모").into() },
            Kind::AirDrop,
            Kind::Imgur { client_id: String::new() },
            Kind::AmazonS3 { server: "s3.amazonaws.com".into(), bucket: String::new(), access_key: String::new(), folder: String::new(), root_url: String::new(), secret_id: new_secret_id() },
            // SFTP Upload default port 22 (BuiltInSwiftActions 0x1000ced10).
            Kind::SftpUpload { host: String::new(), port: 22, user: String::new(), remote_path: String::new(), root_url: String::new(), key_file: PathBuf::new(), secret_id: new_secret_id() },
            Kind::ShortenUrl { secret_id: new_secret_id() },
            Kind::ShortIo { domain: String::new(), secret_id: new_secret_id() },
            Kind::CopyPath { quotes: false },
            Kind::RunAppleScript { source: APPLESCRIPT_DRAG_TEMPLATE.into(), drags: true },
            // InstallApplicationViewController displayView (0x100038fa8) turns both options on when unset.
            Kind::InstallApplication { main_folder: true, trash_source: true },
            Kind::ImgBB { secret_id: new_secret_id(), auto_delete: 0, interval: IMGBB_DEFAULT_INTERVAL },
            Kind::Tinify { secret_id: new_secret_id(), out: Output::SourceFolder },
            // action.py: `os.environ.get("output_folder_option", "3")`.
            Kind::MergePdfs { out: Output::DropBar },
            Kind::FixKoreanNames,
            Kind::ZipForWindows { cp949: false, out: Output::SourceFolder },
        ]
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Tile {
    name: String,
    kind: Kind,
}

#[derive(Serialize, Deserialize, Clone)]
enum Item {
    File(PathBuf),
    Text(String),
}

#[derive(Serialize, Deserialize, Clone)]
struct Grid {
    name: String,
    folders: Vec<Tile>,
    actions: Vec<Tile>,
    icon_size: f32,
    cols: Option<usize>,
    dropbar: Vec<Item>,
    /// dropbars.locked: a locked Siding keeps items after they're used (removeDraggedStackItem 0x10007c07c).
    #[serde(default)]
    dropbar_locked: bool,
}

#[derive(Serialize, Deserialize)]
struct Store {
    grids: Vec<Grid>,
    selected: usize,
    dark: bool,
    play_sounds: bool,
    /// Global shortcut that shows the yard, in global_hotkey's string form ("control+alt+KeyD"); empty: none.
    #[serde(default = "default_hotkey")]
    hotkey: String,
}

/// ⌃⌥D: Dropzone 5 owns F3, so the two apps would open together.
const DEFAULT_HOTKEY: &str = "control+alt+KeyD";

fn default_hotkey() -> String {
    DEFAULT_HOTKEY.into()
}

/// A shortcut in Mac symbols, e.g. "⌃⌥D".
fn hotkey_symbols(s: &str) -> String {
    use global_hotkey::hotkey::{HotKey, Modifiers};
    let Ok(h) = s.parse::<HotKey>() else { return tr("None", "없음").into() };
    let mut out: String = [(Modifiers::CONTROL, '⌃'), (Modifiers::ALT, '⌥'), (Modifiers::SHIFT, '⇧'), (Modifiers::SUPER, '⌘')].iter().filter(|(m, _)| h.mods.contains(*m)).map(|(_, c)| c).collect();
    let k = h.key.to_string();
    out.push_str(k.strip_prefix("Key").or_else(|| k.strip_prefix("Digit")).unwrap_or(&k));
    out
}

/// The shortcut for a key press while recording: needs ⌘, ⌃ or ⌥, except F-keys, which may stand alone.
fn hotkey_from_keys(key: egui::Key, m: egui::Modifiers) -> Option<String> {
    let n = key.name();
    let fkey = n.len() > 1 && n.starts_with('F') && n[1..].parse::<u8>().is_ok();
    if !(m.ctrl || m.alt || m.mac_cmd || fkey) {
        return None;
    }
    let mods: String = [(m.shift, "shift+"), (m.ctrl, "control+"), (m.alt, "alt+"), (m.mac_cmd, "super+")].iter().filter(|(on, _)| *on).map(|(_, t)| *t).collect();
    format!("{mods}{n}").parse::<global_hotkey::hotkey::HotKey>().ok().map(|h| h.into_string())
}

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Folders,
    Actions,
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    DropBar,
    Tile(Section, usize),
    Add(Section),
}

#[derive(Default)]
struct Task {
    label: String,
    progress: Option<f32>,
    running: bool,
    finished: Option<(String, Option<PathBuf>)>,
    error: Option<String>,
    /// Files made by the task that should be put on the Siding when it ends.
    to_dropbar: Vec<PathBuf>,
    /// Text the task wants on the clipboard ($dz.url / $dz.text).
    clipboard: Option<String>,
}

/// What a background job hands back when it succeeds.
#[derive(Default, Debug)]
struct Done {
    msg: String,
    open: Option<String>,
    clipboard: Option<String>,
    dropbar: Vec<PathBuf>,
}

struct Editing {
    section: Section,
    index: Option<usize>,
    tile: Tile,
    /// A password/secret typed in the edit window; saved to the Keychain on Save, never to grids.json.
    secret: String,
}

struct App {
    /// Shorten URL confirmation: (url, secret id) — "Shorten '<url>' using TinyURL?".
    shorten: Option<(String, String)>,
    /// Short.io confirmation (action.py clicked): url, domain, API key.
    shortio_ask: Option<(String, String, String)>,
    /// ImgBB "ask each time" (auto_delete_option 1): key, files, interval.
    imgbb_ask: Option<(String, Vec<PathBuf>, u32)>,
    /// Merge PDFs ordering window (PDFMergeWindowController "Arrange your PDFs"): rows (PDF, problem), selected row, output option.
    merge: Option<(Vec<(PathBuf, Option<&'static str>)>, Option<usize>, Output)>,
    /// Siding files dragged out to another app (filled by the drag callback).
    dragged_out: Arc<Mutex<Vec<PathBuf>>>,
    store: Store,
    persist: bool,
    task: Arc<Mutex<Task>>,
    pending: Vec<PathBuf>,
    /// The pending items were taken from the Siding.
    pending_from_bar: bool,
    add_menu: Option<(Section, Pos2)>,
    editing: Option<Editing>,
    save_text: Option<(PathBuf, String, String)>,
    /// Rename dialog: the tile's kind, the dropped files and the new names typed so far.
    rename: Option<(Kind, Vec<PathBuf>, Vec<String>)>,
    /// Create Note dialog: Notes folder and the text.
    note: Option<(String, String)>,
    shortcuts: Option<Vec<String>>,
    note_folders: Option<Vec<String>>,
    conflict: Option<Conflict>,
    dropbar_open: bool,
    dropbar_text: String,
    settings_open: bool,
    /// Settings is waiting for a key press to become the shortcut.
    recording: bool,
    /// The global shortcut manager and the shortcut registered with it (none in screenshot mode).
    hk: Option<(global_hotkey::GlobalHotKeyManager, Option<global_hotkey::hotkey::HotKey>)>,
    notice: Option<String>,
    shot: Option<PathBuf>,
    frame: u32,
    rects: Vec<(Rect, Target)>,
    sized_to: Option<Vec2>,
    /// Whether each Keychain secret id has a value (asked once; forgotten when an edit saves a secret).
    keys: std::collections::HashMap<String, bool>,
    /// Finder icons of folder and app tiles.
    icons: std::collections::HashMap<PathBuf, Option<egui::TextureHandle>>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default()
}

fn config_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home().join(".config"))
}

fn store_path() -> PathBuf {
    config_dir().join("spurline").join("grids.json")
}

/// Where the store lived under the app's old name; read once when the new file doesn't exist yet.
fn legacy_store_path() -> PathBuf {
    config_dir().join("drop-grid").join("grids.json")
}

/// The saved store's text and whether it came from the legacy path (so it gets saved under the new one).
fn read_store(new: &Path, old: &Path) -> Option<(String, bool)> {
    if new.exists() {
        return std::fs::read_to_string(new).ok().map(|s| (s, false));
    }
    std::fs::read_to_string(old).ok().map(|s| (s, true))
}

/// Files made for the Siding (converted images, merged PDFs, zips).
fn siding_dir() -> PathBuf {
    store_path().with_file_name("Siding Files")
}

fn default_grid(name: &str) -> Grid {
    let h = home();
    Grid {
        name: name.into(),
        folders: vec![
            Tile { name: tr("Desktop", "데스크탑").into(), kind: Kind::Folder { path: h.join("Desktop") } },
            Tile { name: tr("Downloads", "다운로드").into(), kind: Kind::Folder { path: h.join("Downloads") } },
        ],
        actions: vec![
            Tile { name: tr("Copy to Documents", "도큐멘트로 복사").into(), kind: Kind::CopyFiles { dest: h.join("Documents") } },
            Tile { name: Kind::MoveToTrash.title().into(), kind: Kind::MoveToTrash },
            Tile { name: tr("Save Text", "텍스트 저장").into(), kind: Kind::SaveText { dest: h.join("Desktop") } },
        ],
        icon_size: DEFAULT_ICON_SIZE,
        cols: None,
        dropbar: vec![],
        dropbar_locked: false,
    }
}

fn default_store() -> Store {
    Store { grids: vec![default_grid(tr("Main Yard", "메인 야드"))], selected: 0, dark: false, play_sounds: true, hotkey: default_hotkey() }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

fn display_name(p: &Path) -> String {
    let n = file_name(p);
    n.strip_suffix(".app").map(str::to_string).unwrap_or(n)
}

/// A free path in `dir` for `name`: "name", then "name 2", "name 3"... (before the extension).
fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| dir.join(format!("{stem} {n}{ext}"))).find(|c| !c.exists()).unwrap()
}

fn copy_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_recursive(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ())
    }
}

fn move_item(src: &Path, dst: &Path) -> std::io::Result<()> {
    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    // Different volume: copy, then remove the original only after the copy succeeded.
    copy_recursive(src, dst)?;
    if src.is_dir() { std::fs::remove_dir_all(src) } else { std::fs::remove_file(src) }
}

fn trash_dir() -> Option<PathBuf> {
    // shortcut: Windows Recycle Bin isn't supported, add the `trash` crate if Windows matters.
    if cfg!(target_os = "macos") {
        Some(home().join(".Trash"))
    } else if cfg!(target_os = "linux") {
        Some(home().join(".local/share/Trash/files"))
    } else {
        None
    }
}

fn open_path(target: &str) {
    let r = if cfg!(target_os = "macos") {
        Command::new("open").arg(target).spawn()
    } else if cfg!(windows) {
        Command::new("cmd").args(["/C", "start", "", target]).spawn()
    } else {
        Command::new("xdg-open").arg(target).spawn()
    };
    let _ = r;
}

fn open_with(app: &Path, files: &[PathBuf]) {
    let _ = if cfg!(target_os = "macos") {
        Command::new("open").arg("-a").arg(app).args(files).spawn()
    } else {
        Command::new(app).args(files).spawn()
    };
}

fn play_done_sound() {
    if cfg!(target_os = "macos") {
        let _ = Command::new("afplay").arg("/System/Library/Sounds/Glass.aiff").spawn();
    }
}

/// Last path component shortened to 30 characters, as the original's finish message does.
fn short_folder(p: &Path) -> String {
    let n = file_name(p);
    if n.chars().count() > 30 { format!("{}...", n.chars().take(30).collect::<String>()) } else { n }
}

/// OpenURLResolver urlForString: (0x10013e230 → 0x10013de90): trim; empty → none; "/…" or
/// "file://…" → a file; a scheme ("^[A-Za-z][A-Za-z0-9+.-]*:") that isn't a host:port
/// ("^(?:localhost|[^/:?#]+\.[^/:?#]+):[0-9]+(?:[/?#]|$)") is kept; anything else gets "https://".
fn resolve_url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    if s.starts_with('/') {
        return Some(s.to_string());
    }
    if s.to_lowercase().starts_with("file://") {
        return Some(s[7..].to_string());
    }
    let has_scheme = {
        let mut c = s.chars();
        c.next().is_some_and(|f| f.is_ascii_alphabetic())
            && s.find(':').is_some_and(|i| s[1..i].chars().all(|ch| ch.is_ascii_alphanumeric() || "+.-".contains(ch)))
    };
    let host_port = s.split_once(':').is_some_and(|(host, rest)| {
        let host_ok = host == "localhost" || (!host.is_empty() && !host.contains(['/', '?', '#']) && host.trim_matches('.').contains('.') && !host.starts_with('.') && !host.ends_with('.'));
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        host_ok && digits > 0 && rest[digits..].chars().next().is_none_or(|c| "/?#".contains(c))
    });
    Some(if has_scheme && !host_port { s.to_string() } else { format!("https://{s}") })
}

/// New pixel size for Resize Images: one side given keeps the aspect ratio; both given fits inside them (estimated).
fn resize_dims(w: u32, h: u32, want_w: u32, want_h: u32) -> (u32, u32) {
    let (fw, fh) = (w as f64, h as f64);
    let scale = match (want_w, want_h) {
        (0, 0) => 1.0,
        (x, 0) => x as f64 / fw,
        (0, y) => y as f64 / fh,
        (x, y) => (x as f64 / fw).min(y as f64 / fh),
    };
    (((fw * scale).round() as u32).max(1), ((fh * scale).round() as u32).max(1))
}

fn image_format_of(p: &Path) -> Option<ImgFormat> {
    match p.extension()?.to_string_lossy().to_lowercase().as_str() {
        "jpg" | "jpeg" => Some(ImgFormat::Jpg),
        "png" => Some(ImgFormat::Png),
        "tif" | "tiff" => Some(ImgFormat::Tiff),
        "webp" => Some(ImgFormat::Webp),
        _ => None,
    }
}

/// Decode, optionally resize, and write `src` as `format` to `dst`. Re-encoding drops metadata.
/// `keep_icc` carries the colour profile over (preserve_color_profile).
fn write_image(src: &Path, dst: &Path, size: Option<(u32, u32)>, format: ImgFormat, quality: u8, keep_icc: bool) -> Result<(), String> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::open(src).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?.into_decoder().map_err(|e| e.to_string())?;
    let icc = if keep_icc { dec.icc_profile().ok().flatten() } else { None };
    let img = image::DynamicImage::from_decoder(dec).map_err(|e| e.to_string())?;
    let img = match size {
        Some((w, h)) => {
            let (nw, nh) = resize_dims(img.width(), img.height(), w, h);
            img.resize_exact(nw, nh, image::imageops::FilterType::Lanczos3)
        }
        None => img,
    };
    // Write next to the target first so a failure never leaves a half-written file.
    let tmp = dst.with_extension(format!("{}.part", format.ext()));
    let file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut w = std::io::BufWriter::new(file);
    use image::codecs::*;
    let (wd, ht) = (img.width(), img.height());
    let rgba = || img.to_rgba8().into_raw();
    let rgba_t = image::ExtendedColorType::Rgba8;
    let r = match format {
        ImgFormat::Jpg => encode(jpeg::JpegEncoder::new_with_quality(&mut w, quality.clamp(1, 100)), icc, &img.to_rgb8().into_raw(), wd, ht, image::ExtendedColorType::Rgb8),
        // shortcut: the WEBP encoder here is lossless only, so quality is ignored for WEBP.
        ImgFormat::Webp => encode(webp::WebPEncoder::new_lossless(&mut w), icc, &rgba(), wd, ht, rgba_t),
        ImgFormat::Png => encode(png::PngEncoder::new(&mut w), icc, &rgba(), wd, ht, rgba_t),
        ImgFormat::Tiff => encode(tiff::TiffEncoder::new(&mut w), icc, &rgba(), wd, ht, rgba_t),
    }
    .map_err(|e| e.to_string());
    drop(w);
    match r {
        Ok(()) => std::fs::rename(&tmp, dst).map_err(|e| e.to_string()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn encode<E: image::ImageEncoder>(mut enc: E, icc: Option<Vec<u8>>, buf: &[u8], w: u32, h: u32, c: image::ExtendedColorType) -> image::ImageResult<()> {
    if let Some(p) = icc {
        let _ = enc.set_icc_profile(p); // a format that can't hold a profile just drops it
    }
    enc.write_image(buf, w, h, c)
}

/// Empties the GPS block (tag 0x8825) of a TIFF/Exif structure in place. Returns whether one was found.
fn clear_gps_tiff(t: &mut [u8]) -> Option<bool> {
    let le = match t.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |t: &[u8], o: usize| t.get(o..o + 2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) });
    let u32_at = |t: &[u8], o: usize| t.get(o..o + 4).map(|b| if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } as usize);
    let ifd0 = u32_at(t, 4)?;
    let mut found = false;
    for i in 0..u16_at(t, ifd0)? as usize {
        let e = ifd0 + 2 + 12 * i;
        if u16_at(t, e)? != 0x8825 {
            continue;
        }
        let gps = u32_at(t, e + 8)?;
        let n = u16_at(t, gps)? as usize;
        for j in 0..n {
            let ge = gps + 2 + 12 * j;
            let unit = match u16_at(t, ge + 2)? {
                1 | 2 | 6 | 7 => 1,
                3 | 8 => 2,
                4 | 9 | 11 => 4,
                5 | 10 | 12 => 8,
                _ => 0,
            };
            let size = unit * u32_at(t, ge + 4)?;
            if size > 4 {
                let off = u32_at(t, ge + 8)?;
                t.get_mut(off..off + size)?.fill(0);
            }
            t.get_mut(ge..ge + 12)?.fill(0);
        }
        t.get_mut(gps..gps + 2)?.fill(0); // the GPS block now lists no entries
        found = true;
    }
    Some(found)
}

/// "GPS location only": wipe the location from a JPG's Exif or a TIFF, leaving everything else.
fn strip_gps(p: &Path) -> Result<(), String> {
    let mut b = std::fs::read(p).map_err(|e| e.to_string())?;
    let bad = || tr("not a readable JPG or TIFF image", "읽을 수 있는 JPG나 TIFF 이미지가 아니에요").to_string();
    if b.starts_with(&[0xFF, 0xD8]) {
        let mut pos = 2;
        while pos + 4 <= b.len() && b[pos] == 0xFF && !matches!(b[pos + 1], 0xDA | 0xD9) {
            let end = pos + 2 + u16::from_be_bytes([b[pos + 2], b[pos + 3]]) as usize;
            if b[pos + 1] == 0xE1 && b.get(pos + 4..pos + 10) == Some(b"Exif\0\0") {
                let stop = end.min(b.len());
                clear_gps_tiff(b.get_mut(pos + 10..stop).ok_or_else(bad)?);
            }
            pos = end;
        }
    } else if matches!(image_format_of(p), Some(ImgFormat::Tiff)) {
        clear_gps_tiff(&mut b).ok_or_else(bad)?;
    } else {
        return Err(tr("GPS-only removal works on JPG and TIFF images; choose All metadata for this one", "GPS만 제거하기는 JPG와 TIFF 이미지에서만 돼요. 이 이미지는 모든 메타데이터를 선택하세요").into());
    }
    let tmp = p.with_extension("gps.part");
    std::fs::write(&tmp, &b).and_then(|_| std::fs::rename(&tmp, p)).map_err(|e| e.to_string())
}

/// Notes folder names, via the original's own AppleScript (string 0x100836fd8).
fn list_note_folders() -> Vec<String> {
    let script = "tell application \"Notes\" to get name of every folder";
    Command::new("osascript").arg("-e").arg(script).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().split(", ").map(str::to_string).filter(|s| !s.is_empty()).collect()).unwrap_or_default()
}

fn applescript_text(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn create_note(folder: &str, body: &str) -> Result<(), String> {
    let html = body.lines().map(|l| format!("<div>{}</div>", l.replace('&', "&amp;").replace('<', "&lt;"))).collect::<String>();
    let script = format!("tell application \"Notes\" to make new note at folder \"{}\" with properties {{body:\"{}\"}}", applescript_text(folder), applescript_text(&html));
    let out = Command::new("osascript").arg("-e").arg(script).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

fn list_shortcuts() -> Vec<String> {
    Command::new("shortcuts").arg("list").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_string).filter(|s| !s.is_empty()).collect()).unwrap_or_default()
}

// ---------- secrets (macOS Keychain, as the original keeps passwords there) ----------

// Tests use their own services so they never touch the real items.
const KEYCHAIN_SERVICE: &str = if cfg!(test) { "Spurline selftest" } else { "Spurline" };
/// Keychain service under the app's old name; a secret found there is copied to the new service.
const LEGACY_KEYCHAIN_SERVICE: &str = if cfg!(test) { "Drop Grid selftest" } else { "Drop Grid" };

fn new_secret_id() -> String {
    format!("tile-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0))
}

fn secret_get(id: &str) -> Option<String> {
    let find = |service: &str| {
        let o = Command::new("security").args(["find-generic-password", "-s", service, "-a", id, "-w"]).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim_end_matches('\n').to_string()).filter(|s| !s.is_empty())
    };
    find(KEYCHAIN_SERVICE).or_else(|| {
        let old = find(LEGACY_KEYCHAIN_SERVICE)?;
        let _ = secret_set(id, &old); // the old item stays, so a failed copy loses nothing
        Some(old)
    })
}

/// Stores a secret through `security -i` on stdin so it never shows in the process list.
fn secret_set(id: &str, value: &str) -> Result<(), String> {
    use std::io::Write;
    let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let mut child = Command::new("security").arg("-i").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).spawn().map_err(|e| tr(format!("Keychain isn't available: {e}"), format!("키체인을 사용할 수 없어요: {e}")))?;
    let line = format!("add-generic-password -U -s {} -a {} -w {}\n", q(KEYCHAIN_SERVICE), q(id), q(value));
    child.stdin.take().ok_or(tr("Keychain isn't available", "키체인을 사용할 수 없어요"))?.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    child.wait().map_err(|e| e.to_string()).and_then(|s| if s.success() { Ok(()) } else { Err(tr("Couldn't save to the Keychain", "키체인에 저장하지 못했어요").into()) })
}

// ---------- network helpers (system curl) ----------

/// Runs curl; `config` goes to curl's stdin (`-K -`) so credentials stay off the command line.
fn curl(args: &[&str], config: Option<&str>) -> Result<String, String> {
    use std::io::Write;
    let mut c = Command::new("curl");
    c.args(["-sS", "--connect-timeout", "20"]).args(args).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    if config.is_some() {
        c.args(["-K", "-"]).stdin(std::process::Stdio::piped());
    }
    let mut child = c.spawn().map_err(|e| format!("curl: {e}"))?;
    if let (Some(cfg), Some(mut si)) = (config, child.stdin.take()) {
        si.write_all(cfg.as_bytes()).map_err(|e| e.to_string())?;
    }
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).into_owned()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

fn curl_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Percent-encodes everything except unreserved characters (and `/` when `keep_slash`).
fn url_encode(s: &str, keep_slash: bool) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) || (keep_slash && b == b'/') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn join_url(root: &str, name: &str) -> String {
    format!("{}/{}", root.trim_end_matches('/'), url_encode(name, true))
}

fn finish_upload(urls: Vec<String>, root_url: &str) -> Done {
    // Amazon S3 action.rb: "URL is now on clipboard" only when a root URL is set, else "Upload Complete".
    if root_url.trim().is_empty() {
        return Done { msg: tr("Upload Complete", "업로드를 마쳤어요").into(), ..Default::default() };
    }
    let msg = if urls.len() == 1 { tr("URL is now on clipboard", "URL을 클립보드에 넣었어요") } else { tr("URLs are now on clipboard", "URL들을 클립보드에 넣었어요") };
    Done { msg: msg.into(), open: urls.first().cloned(), clipboard: Some(urls.join("\n")), ..Default::default() }
}

/// Imgur action.rb: image types only, one image per upload (albums were dropped), HEIC turned into JPG with sips.
fn upload_imgur(client_id: &str, files: &[PathBuf], page_link: bool, temp: &Path) -> Result<Done, String> {
    const ALLOWED: [&str; 8] = ["jpg", "jpeg", "gif", "tif", "tiff", "png", "bmp", "heic"];
    let ext = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if files.iter().any(|f| !ALLOWED.contains(&ext(f).as_str())) {
        return Err(tr("Only image files are supported", "이미지 파일만 올릴 수 있어요").into());
    }
    if files.len() > 1 {
        return Err(tr("Imgur Album Upload: the Imgur API no longer supports albums. Drop one image at a time.", "Imgur API가 더 이상 앨범을 지원하지 않아요. 이미지를 하나씩 놓아 주세요.").into());
    }
    if client_id.trim().is_empty() {
        return Err(tr("Set your Imgur Client ID in this action's settings first.", "먼저 이 액션의 설정에서 Imgur Client ID를 입력하세요.").into());
    }
    let mut file = files[0].clone();
    if ext(&file) == "heic" {
        std::fs::create_dir_all(temp).map_err(|e| e.to_string())?;
        let out = temp.join(format!("{}.jpg", file.file_stem().unwrap_or_default().to_string_lossy()));
        let o = Command::new("sips").args(["-s", "format", "jpeg"]).arg(&file).arg("--out").arg(&out).output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(format!("{}: {}", tr("Failed to convert HEIC file", "HEIC 파일을 변환하지 못했어요"), String::from_utf8_lossy(&o.stderr).trim()));
        }
        file = out;
    }
    let cfg = format!("header = {}\nform = {}\n", curl_quote(&format!("Authorization: Client-ID {}", client_id.trim())), curl_quote(&format!("image=@{}", curl_quote(&file.to_string_lossy()))));
    let body = curl(&["https://api.imgur.com/3/image"], Some(&cfg))?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| format!("{}: {}", tr("Imgur sent an unexpected reply", "Imgur에서 예상하지 못한 응답이 왔어요"), short_label(&body, 200)))?;
    if v["success"] != true {
        // Imgur answers either {data:{error}} or {errors:[{detail}]} (e.g. "Too Many Requests").
        let msg = v["data"]["error"].as_str().or(v["data"]["error"]["message"].as_str()).or(v["errors"][0]["detail"].as_str());
        return Err(msg.map(|m| format!("Imgur: {m}")).unwrap_or_else(|| short_label(&body, 200)));
    }
    // Option held: the image page instead of the direct link.
    let url = if page_link { format!("https://imgur.com/{}", v["data"]["id"].as_str().unwrap_or_default()) } else { v["data"]["link"].as_str().unwrap_or_default().to_string() };
    Ok(Done { msg: tr("URL is now on clipboard", "URL을 클립보드에 넣었어요").into(), open: Some(url.clone()), clipboard: Some(url), ..Default::default() })
}

/// Region for AWS signing from an endpoint like s3.eu-west-2.amazonaws.com; us-east-1 otherwise.
fn s3_region(server: &str) -> String {
    let host = server.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or("");
    let rest = host.strip_prefix("s3.").or_else(|| host.strip_prefix("s3-")).unwrap_or("");
    rest.strip_suffix(".amazonaws.com").filter(|r| !r.is_empty() && !r.contains('.')).unwrap_or("us-east-1").to_string()
}

/// Amazon S3 action.rb / s3.rb: no folders; the key is `<folder>/<name>`, made unique with -1, -2...; public-read.
fn upload_s3(server: &str, bucket: &str, access_key: &str, secret: &str, folder: &str, root_url: &str, files: &[PathBuf], progress: &dyn Fn(String, f32)) -> Result<Done, String> {
    if files.iter().any(|f| f.is_dir()) {
        return Err(tr("Uploading folders not supported", "폴더는 올릴 수 없어요").into());
    }
    let host = server.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/');
    let bucket = bucket.trim().to_lowercase();
    let sig = format!("aws:amz:{}:s3", s3_region(server));
    let cfg = format!("user = {}\n", curl_quote(&format!("{}:{}", access_key.trim(), secret)));
    let mut urls = vec![];
    for (n, f) in files.iter().enumerate() {
        let name = file_name(f);
        progress(tr(format!("Uploading {name}..."), format!("{name} 올리는 중…")), n as f32 / files.len() as f32);
        let dir = folder.trim().trim_end_matches('/');
        let base = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
        let (stem, ext) = match base.rfind('.').filter(|i| !base[*i..].contains('/')) {
            Some(i) => (base[..i].to_string(), base[i..].to_string()),
            None => (base.clone(), String::new()),
        };
        let url_for = |key: &str| format!("https://{host}/{bucket}/{}", url_encode(key, true));
        let mut key = base.clone();
        for count in 1.. {
            let code = curl(&["--aws-sigv4", &sig, "-I", "-o", "/dev/null", "-w", "%{http_code}", &url_for(&key)], Some(&cfg))?;
            match code.trim() {
                "200" => key = format!("{stem}-{count}{ext}"),
                "403" => return Err(tr("Access to the specified bucket was forbidden. Check your Access Key ID and Secret.", "버킷에 접근할 수 없어요. Access Key ID와 Secret을 확인하세요.").into()),
                _ => break,
            }
        }
        let mime = Command::new("file").args(["-b", "--mime-type"]).arg(f).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        let path = f.to_string_lossy().into_owned();
        let ct = format!("Content-Type: {}", if mime.is_empty() { "application/octet-stream" } else { &mime });
        curl(&["--fail-with-body", "--aws-sigv4", &sig, "-H", "x-amz-acl: public-read", "-H", &ct, "-T", &path, &url_for(&key)], Some(&cfg))?;
        // action.rb links root_url + the uploaded file's base name.
        urls.push(join_url(root_url, key.rsplit('/').next().unwrap_or(&key)));
    }
    Ok(finish_upload(urls, root_url))
}

/// SFTP Upload: scp over SFTP. Option held zips the files first. A saved password is given to ssh
/// through a one-off SSH_ASKPASS helper that reads it from the Keychain.
#[allow(clippy::too_many_arguments)]
fn upload_sftp(host: &str, port: u16, user: &str, remote_path: &str, root_url: &str, key_file: &Path, secret_id: &str, files: &[PathBuf], zip: bool, temp: &Path, progress: &dyn Fn(String, f32)) -> Result<Done, String> {
    std::fs::create_dir_all(temp).map_err(|e| tr(format!("Failed to create zip temporary directory {e}"), format!("압축용 임시 폴더를 만들지 못했어요: {e}")))?;
    let mut items = files.to_vec();
    if zip {
        // SFTPUpload (0x10014d620, alert 0x100150cc0 area / string 0x10083e3b0): zip several files or one folder only.
        if !sftp_zip_allowed(files) {
            return Err(tr("You can only drop multiple files or a folder which will be zipped and uploaded.\n\nYou cannot currently drop multiple folders or a mix of files/folders when zipping.", "압축해서 올릴 때는 여러 파일이나 폴더 하나만 놓을 수 있어요.\n\n여러 폴더나 파일과 폴더를 섞어서 놓을 수는 없어요.").into());
        }
        progress(tr("Zipping files...", "파일을 압축하는 중…").into(), 0.0);
        let name = if files.len() == 1 { format!("{}.zip", file_name(&files[0])) } else { "Archive.zip".into() };
        let out = unique_dest(temp, &name);
        for f in files {
            let o = Command::new("zip").current_dir(f.parent().unwrap_or(Path::new("/"))).arg("-qry").arg(&out).arg(file_name(f)).output().map_err(|e| e.to_string())?;
            if !o.status.success() {
                return Err(format!("{}: {}", tr("Zipping failed", "압축하지 못했어요"), String::from_utf8_lossy(&o.stderr).trim()));
            }
        }
        items = vec![out];
    }
    let has_secret = secret_get(secret_id).is_some();
    let helper = temp.join(format!("askpass-{}", std::process::id()));
    if has_secret {
        std::fs::write(&helper, format!("#!/bin/sh\nexec /usr/bin/security find-generic-password -s '{KEYCHAIN_SERVICE}' -a '{secret_id}' -w\n")).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700));
        }
    }
    // Same connection settings for ssh (port flag -p) and scp (-P).
    let connect = |prog: &str, port_flag: &str| {
        let mut c = Command::new(prog);
        c.args([port_flag, &port.to_string(), "-o", "StrictHostKeyChecking=accept-new", "-o", "ConnectTimeout=20"]).stdin(std::process::Stdio::null());
        if !key_file.as_os_str().is_empty() {
            c.arg("-i").arg(key_file);
        }
        if has_secret {
            c.env("SSH_ASKPASS", &helper).env("SSH_ASKPASS_REQUIRE", "force").env("DISPLAY", ":0");
        } else {
            c.args(["-o", "BatchMode=yes"]);
        }
        c
    };
    let fail = |o: &std::process::Output, what: String| {
        let err = String::from_utf8_lossy(&o.stderr);
        if !key_file.as_os_str().is_empty() && !has_secret && err.contains("passphrase") {
            tr("This SSH key is passphrase-protected but no passphrase was provided.\n\nEnter the key's passphrase in the Passphrase field.", "이 SSH 키에는 암호가 걸려 있는데 암호를 입력하지 않았어요.\n\n암호 칸에 키 암호를 입력하세요.").to_string()
        } else {
            format!("{what}{}", err.trim())
        }
    };
    let login = format!("{}@{}", user.trim(), host.trim());
    let remote = remote_path.trim().trim_end_matches('/');
    let remote = if remote.is_empty() { "." } else { remote };
    // "Creating directories..." then the remote path is made if missing (0x10014d620 → alert 0x100150cc0).
    progress(tr("Creating directories...", "폴더를 만드는 중…").into(), 0.05);
    let o = connect("ssh", "-p").arg(&login).arg(format!("mkdir -p {}", shell_quote(remote))).output().map_err(|e| format!("ssh: {e}"))?;
    if !o.status.success() {
        let msg = tr(format!("Failed to create remote directory at path \"{remote}\"\n\nCheck your remote path and ensure you have permissions to write to this path."), format!("원격 경로 \"{remote}\"에 폴더를 만들지 못했어요.\n\n원격 경로와 쓰기 권한을 확인하세요."));
        // ssh exits 255 when it couldn't connect or log in; anything else is mkdir itself failing.
        return Err(if o.status.code() == Some(255) { fail(&o, tr("SFTP connection failed: ", "SFTP 연결 실패: ").into()) } else { msg });
    }
    progress(tr("Starting transfer...", "전송을 시작하는 중…").into(), 0.1);
    let o = connect("scp", "-P").args(["-q", "-r"]).args(&items).arg(format!("{login}:{remote}/")).output().map_err(|e| format!("scp: {e}"))?;
    let _ = std::fs::remove_file(&helper);
    if !o.status.success() {
        return Err(fail(&o, tr("SFTP upload failed: ", "SFTP 업로드 실패: ").into()));
    }
    Ok(finish_upload(items.iter().map(|f| join_url(root_url, &file_name(f))).collect(), root_url))
}

/// Zipping takes several plain files, or exactly one folder (string 0x10083e3b0).
fn sftp_zip_allowed(files: &[PathBuf]) -> bool {
    (files.len() == 1 && files[0].is_dir()) || files.iter().all(|f| !f.is_dir())
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Shorten URL shortener.rb: no scheme → http://; tinyurl.com links are expanded by following redirects;
/// others are shortened (API token → api.tinyurl.com/create, else tinyurl.com/api-create.php).
fn tiny_url(input: &str, token: Option<String>) -> Result<Done, String> {
    let url = normalize_short_url(input).ok_or(tr("No valid URL on clipboard to shorten", "클립보드에 줄일 수 있는 URL이 없어요"))?;
    if is_tinyurl(&url) {
        let out = curl(&["-L", "-o", "/dev/null", "-w", "%{url_effective}", &url], None)?;
        let out = out.trim().to_string();
        return if out.is_empty() { Err(tr("Error expanding URL", "URL을 풀지 못했어요").into()) } else { Ok(Done { msg: tr("Expanded URL is now on clipboard", "원래 URL을 클립보드에 넣었어요").into(), open: Some(out.clone()), clipboard: Some(out), ..Default::default() }) };
    }
    let short = match token {
        Some(t) => {
            let cfg = format!("header = {}\n", curl_quote(&format!("Authorization: Bearer {t}")));
            let body = serde_json::json!({ "url": url }).to_string();
            let reply = curl(&["-H", "Content-Type: application/json", "-H", "accept: application/json", "--data", &body, "https://api.tinyurl.com/create"], Some(&cfg))?;
            let v: serde_json::Value = serde_json::from_str(&reply).map_err(|_| tr("Error shortening URL", "URL을 줄이지 못했어요").to_string())?;
            match v["code"].as_i64() {
                Some(0) => v["data"]["tiny_url"].as_str().unwrap_or_default().to_string(),
                Some(1) => return Err(tr("TinyURL Authorization failed. Check the API Token in the action options is set correctly.", "TinyURL 인증에 실패했어요. 액션 옵션의 API 토큰을 확인하세요.").into()),
                c => return Err(v["errors"][0].as_str().map(str::to_string).unwrap_or_else(|| format!("{}: {}", tr("TinyURL returned error code", "TinyURL 오류 코드"), c.unwrap_or(-1)))),
            }
        }
        None => curl(&["--fail", &format!("https://tinyurl.com/api-create.php?url={}", url_encode(&url, false))], None)?.trim().to_string(),
    };
    if short.is_empty() {
        return Err(tr("Error shortening URL", "URL을 줄이지 못했어요").into());
    }
    Ok(Done { msg: tr("URL is now on clipboard", "URL을 클립보드에 넣었어요").into(), open: Some(short.clone()), clipboard: Some(short), ..Default::default() })
}

/// Short.io action.py: `urlparse(url)` must have a scheme and a host (netloc), else "Invalid URL".
fn shortio_valid_url(s: &str) -> bool {
    let Some((scheme, rest)) = s.trim().split_once("://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && !host.is_empty()
}

/// Short.io action.py shorten_url(): body is `{"domain", "originalURL"}`.
fn shortio_body(domain: &str, url: &str) -> String {
    serde_json::json!({ "domain": domain, "originalURL": url }).to_string()
}

/// Reply field `shortURL`; anything else is action.py's failure text.
fn shortio_parse(reply: &str) -> Result<String, String> {
    serde_json::from_str::<serde_json::Value>(reply).ok().and_then(|v| v["shortURL"].as_str().map(str::to_string)).ok_or_else(|| tr("Failed to shorten URL.\nCheck your API key and domain.", "URL을 줄이지 못했어요.\nAPI 키와 도메인을 확인하세요.").into())
}

/// Short.io action.py: POST https://api.short.io/links with the raw key in `authorization` (kept off the command line).
fn shortio(domain: &str, key: &str, url: &str) -> Result<Done, String> {
    let cfg = format!("header = {}\n", curl_quote(&format!("authorization: {key}")));
    let reply = curl(&["-H", "content-type: application/json", "--data", &shortio_body(domain, url), "https://api.short.io/links"], Some(&cfg))?;
    let short = shortio_parse(&reply)?;
    Ok(Done { msg: tr("URL Shortened", "URL을 줄였어요").into(), open: Some(short.clone()), clipboard: Some(short), ..Default::default() })
}

fn normalize_short_url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return None;
    }
    let url = if s.contains("://") { s.to_string() } else { format!("http://{s}") };
    let host = url.split("://").nth(1)?.split(['/', '?', '#']).next()?;
    (!host.is_empty()).then_some(url)
}

fn is_tinyurl(url: &str) -> bool {
    url.starts_with("http://tinyurl.com/") || url.starts_with("https://tinyurl.com/")
}

fn read_clipboard() -> String {
    Command::new("pbpaste").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// DropbarController copyToClipboardFromDropBar (0x1000855ec): files win over text, texts join with "\n",
/// the title says "Item", or "Stack" when more than one item was copied.
fn dropbar_clip(items: &[Item]) -> (String, Vec<PathBuf>, String) {
    let files: Vec<PathBuf> = items.iter().filter_map(|i| if let Item::File(p) = i { Some(p.clone()) } else { None }).collect();
    let texts: Vec<&str> = items.iter().filter_map(|i| if let Item::Text(t) = i { Some(t.as_str()) } else { None }).collect();
    let what = if files.len() + texts.len() > 1 { "Stack" } else { "Item" };
    let body = if files.is_empty() { "Text" } else { "Files" };
    let msg = tr(format!("Siding {what} Copied to Clipboard — {body} now on clipboard"), format!("대기선의 {}을 클립보드에 복사했어요", if files.is_empty() { "텍스트" } else { "파일" }));
    (texts.join("\n"), files, msg)
}

/// Puts files on the clipboard as file URLs, as the original does (NSPasteboardTypeFileURL).
#[cfg(target_os = "macos")]
fn copy_files_to_clipboard(files: &[PathBuf]) -> bool {
    use objc2::rc::Retained;
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::{NSArray, NSString, NSURL};
    unsafe {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        let urls: Vec<Retained<NSURL>> = files.iter().map(|f| NSURL::fileURLWithPath(&NSString::from_str(&f.to_string_lossy()))).collect();
        pb.writeObjects(&Retained::cast(NSArray::from_vec(urls)))
    }
}

#[cfg(not(target_os = "macos"))]
fn copy_files_to_clipboard(_files: &[PathBuf]) -> bool {
    false
}

/// AirDrop (built-in): hands the files to macOS's AirDrop sharing service. Must run on the main thread.
#[cfg(target_os = "macos")]
fn airdrop(files: &[PathBuf]) -> Result<(), String> {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSSharingService, NSSharingServiceNameSendViaAirDrop};
    use objc2_foundation::{NSArray, NSString, NSURL};
    unsafe {
        let svc = NSSharingService::sharingServiceNamed(NSSharingServiceNameSendViaAirDrop).ok_or(tr("AirDrop isn't available on this Mac", "이 Mac에서는 AirDrop을 사용할 수 없어요"))?;
        let urls: Vec<Retained<NSURL>> = files.iter().map(|f| NSURL::fileURLWithPath(&NSString::from_str(&f.to_string_lossy()))).collect();
        let items: Retained<NSArray> = Retained::cast(NSArray::from_vec(urls));
        if !svc.canPerformWithItems(Some(&items)) {
            return Err(tr("AirDrop can't send these items", "AirDrop으로 이 항목을 보낼 수 없어요").into());
        }
        svc.performWithItems(&items);
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn airdrop(_: &[PathBuf]) -> Result<(), String> {
    Err("AirDrop is only on macOS".into())
}

// ---------- custom script actions (.dzbundle) ----------

/// The "# Key: value" header lines at the top of action.rb / action.py.
fn bundle_info(bundle: &Path) -> Vec<(String, String)> {
    let script = ["action.rb", "action.py"].iter().map(|n| bundle.join(n)).find(|p| p.exists());
    let text = script.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    text.lines()
        .take_while(|l| l.starts_with('#') || l.trim().is_empty())
        .filter_map(|l| l.trim_start_matches('#').split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn bundle_value(bundle: &Path, key: &str) -> Option<String> {
    bundle_info(bundle).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// Our own runner for the Dropzone action API: each `$dz`/`dz` call prints one protocol line
/// ("Begin_Message: …", "Progress: …", newlines as "[;n") and waits for an acknowledgement line.
const RUBY_RUNNER: &str = r#"$stdout.sync = true
class SpurlineApi
  def send_output(l); puts l.to_s.gsub("\n", "[;n"); $stdin.gets; end
  def determinate(v); send_output("Determinate: #{v ? 1 : 0}"); end
  def begin(m); send_output("Begin_Message: #{m}"); end
  def finish(m); send_output("Finish_Message: #{m}"); end
  def fail(m); send_output("Fail: #{m}"); exit; end
  def alert(t, m); send_output("Alert_Title: #{t}"); send_output("Alert: #{m}"); end
  def error(t, m); send_output("Error_Title: #{t}"); send_output("Error: #{m}"); exit; end
  def percent(v); send_output("Progress: #{v}"); end
  def url(u, t = nil); send_output("URL: #{u || 0}"); end
  def text(t); send_output("Text: #{t || 0}"); end
  def temp_folder; d = File.join(ENV['support_folder'], 'Temp'); Dir.mkdir(d) unless File.directory?(d); d; end
  def add_dropbar(paths); paths.each { |p| send_output("Add_Dropbar: #{p}") }; end
  def read_clipboard; `pbpaste`; end
  def output_file(p); end
  def save_value(n, v); end
  def remove_value(n); end
end
$dz = SpurlineApi.new
bundle, event = ARGV[0], ARGV[1]
$items = ARGV[2..-1]
Dir.chdir(bundle)
$:.unshift(bundle)
load File.join(bundle, 'action.rb')
method(event).call
"#;

const PYTHON_RUNNER: &str = r#"import sys, os, types, subprocess
bundle, event, items = sys.argv[1], sys.argv[2], sys.argv[3:]
def _send(l):
    sys.stdout.write(str(l).replace("\n", "[;n") + "\n"); sys.stdout.flush(); sys.stdin.readline()
def _fail(m): _send("Fail: %s" % m); sys.exit(0)
def _error(t, m): _send("Error_Title: %s" % t); _send("Error: %s" % m); sys.exit(0)
def _temp():
    d = os.path.join(os.environ["support_folder"], "Temp"); os.makedirs(d, exist_ok=True); return d
dz = types.ModuleType("dz")
dz.determinate = lambda v: _send("Determinate: %d" % (1 if v else 0))
dz.begin = lambda m: _send("Begin_Message: %s" % m)
dz.finish = lambda m: _send("Finish_Message: %s" % m)
dz.fail = _fail
dz.error = _error
dz.alert = lambda t, m: (_send("Alert_Title: %s" % t), _send("Alert: %s" % m))
dz.percent = lambda v: _send("Progress: %s" % v)
dz.url = lambda u, title=None: _send("URL: %s" % (u if u else 0))
dz.text = lambda t: _send("Text: %s" % (t if t else 0))
dz.temp_folder = _temp
dz.add_dropbar = lambda paths: [_send("Add_Dropbar: %s" % p) for p in paths]
dz.read_clipboard = lambda: subprocess.run(["pbpaste"], capture_output=True, text=True).stdout
dz.output_file = lambda p: None
dz.save_value = lambda n, v: None
dz.remove_value = lambda n: None
sys.modules["dz"] = dz
os.chdir(bundle); sys.path.insert(0, bundle)
g = {"__name__": "action", "items": items, "dz": dz}
exec(compile(open("action.py").read(), "action.py", "exec"), g)
g[event]()
"#;

/// Runs a .dzbundle's `dragged` or `clicked` and turns its protocol lines into progress and a result.
fn run_script(bundle: &Path, files: &[PathBuf], option_key: bool, support: &Path, progress: &dyn Fn(Option<String>, Option<Option<f32>>)) -> Result<Done, String> {
    use std::io::{BufRead, Write};
    let python = bundle.join("action.py").exists();
    if !python && !bundle.join("action.rb").exists() {
        return Err(tr("This bundle has no action.rb or action.py", "이 번들에는 action.rb나 action.py가 없어요").into());
    }
    std::fs::create_dir_all(support).map_err(|e| e.to_string())?;
    let runner = support.join(if python { "runner.py" } else { "runner.rb" });
    std::fs::write(&runner, if python { PYTHON_RUNNER } else { RUBY_RUNNER }).map_err(|e| e.to_string())?;
    let event = if files.is_empty() { "clicked" } else { "dragged" };
    let mut c = Command::new(if python { "/usr/bin/python3" } else { "/usr/bin/ruby" });
    c.arg(&runner).arg(bundle).arg(event).args(files).current_dir(bundle);
    c.env("support_folder", support).env("KEY_MODIFIERS", if option_key { "Option" } else { "" });
    c.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = c.spawn().map_err(|e| tr(format!("Couldn't start the action: {e}"), format!("액션을 시작하지 못했어요: {e}")))?;
    let mut stdin = child.stdin.take().ok_or("no input")?;
    let stdout = std::io::BufReader::new(child.stdout.take().ok_or("no output")?);
    let mut done = Done::default();
    let (mut fail, mut err_title, mut alert_title) = (None, String::new(), String::new());
    for line in stdout.lines() {
        let line = line.map_err(|e| e.to_string())?.replace("[;n", "\n");
        let (k, v) = line.split_once(": ").unwrap_or((line.as_str(), ""));
        // Plain `puts`/`print` output is debug text: it's neither acted on nor acknowledged.
        const KEYS: [&str; 13] = ["Begin_Message", "Determinate", "Progress", "Finish_Message", "URL", "Text", "Add_Dropbar", "Fail", "Error_Title", "Error", "Alert_Title", "Alert", "Complete_Add_Dropbar"];
        if !KEYS.contains(&k) {
            continue;
        }
        match k {
            "Begin_Message" => progress(Some(v.to_string()), None),
            "Determinate" if v == "0" => progress(None, Some(None)),
            "Progress" => progress(None, Some(v.trim().parse::<f32>().ok().map(|p| p / 100.0))),
            "Finish_Message" => done.msg = v.to_string(),
            "URL" if v != "0" => {
                done.open = Some(v.to_string());
                done.clipboard = Some(v.to_string());
            }
            "Text" if v != "0" => done.clipboard = Some(v.to_string()),
            "Add_Dropbar" => done.dropbar.push(PathBuf::from(v)),
            "Fail" => fail = Some(v.to_string()),
            "Error_Title" => err_title = v.to_string(),
            "Error" => fail = Some(if err_title.is_empty() { v.to_string() } else { format!("{err_title}: {v}") }),
            "Alert_Title" => alert_title = v.to_string(),
            "Alert" => done.msg = if alert_title.is_empty() { v.to_string() } else { format!("{alert_title}: {v}") },
            _ => {}
        }
        let _ = stdin.write_all(b"\n");
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if let Some(f) = fail {
        return Err(f);
    }
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(tr("The action failed", "액션이 실패했어요")).to_string());
    }
    if done.msg.is_empty() {
        done.msg = tr("Done", "완료했어요").into();
    }
    Ok(done)
}

/// A small Siding glyph (two offset squares) for the menu bar and drag images.
fn glyph_rgba(size: u32) -> Vec<u8> {
    let s = size as i32;
    let mut px = vec![0u8; (size * size * 4) as usize];
    let w = (s / 11).max(1);
    let mut square = |x0: i32, y0: i32, len: i32, dashed: bool| {
        for y in y0..y0 + len {
            for x in x0..x0 + len {
                let edge = x - x0 < w || x0 + len - 1 - x < w || y - y0 < w || y0 + len - 1 - y < w;
                let dash = !dashed || ((x + y) / (s / 8).max(2)) % 2 == 0;
                if edge && dash && (0..s).contains(&x) && (0..s).contains(&y) {
                    let i = ((y * s + x) * 4) as usize;
                    px[i..i + 4].copy_from_slice(&[0, 0, 0, 255]);
                }
            }
        }
    };
    square(s / 10, s / 10, s * 6 / 10, true);
    square(s * 3 / 10, s * 3 / 10, s * 6 / 10, false);
    px
}

// ---------- more actions from the original's option schema (0x1001172d0) ----------

/// Copy Path: one path per line, in quotes when enclose_paths_in_quotes is on.
fn copy_paths(files: &[PathBuf], quotes: bool) -> String {
    files.iter().map(|f| if quotes { format!("\"{}\"", f.display()) } else { f.display().to_string() }).collect::<Vec<_>>().join("\n")
}

/// Script put in when "Dropped files" is picked on an empty script (RunAppleScriptViewController handlesSelected: 0x100026af7; string 0x100831b23).
const APPLESCRIPT_DRAG_TEMPLATE: &str = "# Files dropped on this action are set for you in the draggedFiles list\nrepeat with i from 1 to number of items in draggedFiles\n   set draggedFile to item i of draggedFiles\n   # Do something with each POSIX file\n   \n\nend repeat\n";

/// The original puts `draggedFiles` (a list of POSIX files) in front of the script (prelude string 0x10083d970).
/// Here the list is written out literally, so no System Events permission is needed.
/// shortcut: a script with its own `on run` handler gets only `argv`, since AppleScript refuses code outside it.
fn applescript_with_files(source: &str, files: &[PathBuf]) -> String {
    if source.lines().any(|l| l.trim_start().to_lowercase().starts_with("on run")) {
        return source.to_string();
    }
    let list: Vec<String> = files.iter().map(|f| format!("POSIX file \"{}\"", f.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""))).collect();
    format!("set draggedFiles to {{{}}}\n{source}", list.join(", "))
}

/// Run AppleScript: the script comes in on stdin; dropped paths are `draggedFiles` and also `on run argv` arguments.
fn run_applescript(source: &str, files: &[PathBuf]) -> Result<String, String> {
    use std::io::Write;
    let source = &applescript_with_files(source, files);
    let mut child = Command::new("/usr/bin/osascript")
        .arg("-")
        .args(files)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    child.stdin.take().ok_or("no input")?.write_all(source.as_bytes()).map_err(|e| e.to_string())?;
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
    } else {
        // "AppleScript Error" alert title (string 0x10083db70).
        Err(format!("{}: {}", tr("AppleScript Error", "AppleScript 오류"), String::from_utf8_lossy(&o.stderr).trim()))
    }
}

/// Install Application: an .app is copied in; a .dmg is mounted and its app copied; a .zip is expanded
/// first. Goes to ~/Applications, or /Applications with force_main_applications_folder.
fn apps_folder(main_folder: bool) -> PathBuf {
    if main_folder { PathBuf::from("/Applications") } else { home().join("Applications") }
}

fn install_app(src: &Path, dest_dir: &Path, trash_source: bool, temp: &Path, progress: &dyn Fn(String, f32)) -> Result<Done, String> {
    let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let find_app = |dir: &Path| std::fs::read_dir(dir).ok().and_then(|r| r.filter_map(|e| e.ok().map(|e| e.path())).find(|p| p.extension().is_some_and(|e| e == "app")));
    let mut mounted: Option<PathBuf> = None;
    let app = match ext.as_str() {
        "app" => src.to_path_buf(),
        "zip" => {
            let out = unique_dest(temp, &format!("install-{}", std::process::id()));
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let o = Command::new("ditto").args(["-x", "-k"]).arg(src).arg(&out).output().map_err(|e| e.to_string())?;
            if !o.status.success() {
                return Err(tr(format!("Couldn't expand {}", file_name(src)), format!("{}의 압축을 풀지 못했어요", file_name(src))));
            }
            find_app(&out).ok_or(tr("No application found in the zip file", "zip 파일에 앱이 없어요"))?
        }
        "dmg" => {
            let point = unique_dest(temp, &format!("mount-{}", std::process::id()));
            std::fs::create_dir_all(&point).map_err(|e| e.to_string())?;
            let o = Command::new("hdiutil").args(["attach", "-nobrowse", "-noautoopen", "-readonly", "-mountpoint"]).arg(&point).arg(src).stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
            if !o.status.success() {
                return Err(format!("{}: {}", tr(format!("Couldn't open {}", file_name(src)), format!("{}을(를) 열지 못했어요", file_name(src))), String::from_utf8_lossy(&o.stderr).trim()));
            }
            mounted = Some(point.clone());
            match find_app(&point) {
                Some(a) => a,
                None => {
                    let _ = Command::new("hdiutil").args(["detach", "-quiet"]).arg(&point).output();
                    return Err(tr("No application found in the disk image", "디스크 이미지에 앱이 없어요").into());
                }
            }
        }
        _ => return Err(tr("Drop an application, a .dmg or a .zip", "앱, .dmg 또는 .zip 파일을 놓으세요").into()),
    };
    let name = file_name(&app);
    progress(tr(format!("Installing {}...", display_name(&app)), format!("{} 설치하는 중…", display_name(&app))), 0.2); // "Installing %@..." (0x100836b7c)
    let r = std::fs::create_dir_all(&dest_dir).and_then(|_| transfer(&app, &dest_dir.join(&name), false)).map_err(|e| e.to_string());
    if let Some(p) = mounted {
        let _ = Command::new("hdiutil").args(["detach", "-quiet"]).arg(&p).output();
    }
    r?;
    if trash_source {
        if let Some(t) = trash_dir() {
            let _ = std::fs::create_dir_all(&t).and_then(|_| move_item(src, &unique_dest(&t, &file_name(src))));
        }
    }
    let installed = dest_dir.join(&name);
    Ok(Done { msg: tr(format!("{} Successfully Installed", display_name(&installed)), format!("{}을(를) 설치했어요", display_name(&installed))), open: Some(installed.to_string_lossy().into_owned()), ..Default::default() })
}

/// ImgBB: images only; POST api.imgbb.com/1/upload with the key; `expiration` seconds when auto-delete is on.
fn upload_imgbb(key: &str, files: &[PathBuf], expiration: Option<u32>, progress: &dyn Fn(String, f32)) -> Result<Done, String> {
    if files.iter().any(|f| image_format_of(f).is_none() && !f.extension().is_some_and(|e| ["gif", "bmp", "heic"].contains(&e.to_string_lossy().to_lowercase().as_str()))) {
        return Err(tr("Only image files are supported", "이미지 파일만 올릴 수 있어요").into());
    }
    let mut url = format!("https://api.imgbb.com/1/upload?key={}", url_encode(key.trim(), false));
    if let Some(s) = expiration {
        url += &format!("&expiration={}", s.clamp(60, 15_552_000)); // ImgBB accepts 60 s to 180 days
    }
    let cfg = format!("url = {}\n", curl_quote(&url)); // the key stays off the command line
    let mut links = vec![];
    for (i, f) in files.iter().enumerate() {
        progress(tr(format!("Uploading {}...", file_name(f)), format!("{} 올리는 중…", file_name(f))), i as f32 / files.len() as f32);
        let form = format!("{cfg}form = {}\n", curl_quote(&format!("image=@{}", curl_quote(&f.to_string_lossy()))));
        let body = curl(&[], Some(&form))?;
        let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| format!("{}: {}", tr("ImgBB sent an unexpected reply", "ImgBB에서 예상하지 못한 응답이 왔어요"), short_label(&body, 200)))?;
        if v["success"] != true {
            return Err(v["error"]["message"].as_str().unwrap_or(tr("ImgBB upload failed", "ImgBB에 올리지 못했어요")).to_string());
        }
        links.push(v["data"]["url"].as_str().unwrap_or_default().to_string());
    }
    let msg = if links.len() == 1 { tr("URL is now on clipboard", "URL을 클립보드에 넣었어요") } else { tr("URLs are now on clipboard", "URL들을 클립보드에 넣었어요") };
    Ok(Done { msg: msg.into(), open: links.first().cloned(), clipboard: Some(links.join("\n")), ..Default::default() })
}

/// Tinify: each image is sent to api.tinify.com/shrink and the compressed result saved where `out` says.
fn tinify(key: &str, files: &[PathBuf], out: &Output, dropbar_dir: &Path, progress: &dyn Fn(String, f32)) -> Result<Done, String> {
    let cfg = format!("user = {}\n", curl_quote(&format!("api:{}", key.trim())));
    let mut made = vec![];
    let (mut before, mut after) = (0u64, 0u64);
    for (i, f) in files.iter().enumerate() {
        if !matches!(image_format_of(f), Some(ImgFormat::Png | ImgFormat::Jpg | ImgFormat::Webp)) {
            return Err(format!("{}: {}", file_name(f), tr("Tinify compresses PNG, JPG and WEBP images", "Tinify는 PNG, JPG, WEBP 이미지만 압축해요")));
        }
        progress(tr(format!("Compressing {}...", file_name(f)), format!("{} 압축하는 중…", file_name(f))), i as f32 / files.len() as f32);
        let reply = curl(&["--data-binary", &format!("@{}", f.display()), "https://api.tinify.com/shrink"], Some(&cfg))?;
        let v: serde_json::Value = serde_json::from_str(&reply).map_err(|_| tr("Tinify sent an unexpected reply", "Tinify에서 예상하지 못한 응답이 왔어요").to_string())?;
        let Some(src) = v["output"]["url"].as_str() else {
            return Err(v["message"].as_str().unwrap_or(tr("Tinify compression failed", "Tinify로 압축하지 못했어요")).to_string());
        };
        let dir = match out {
            Output::SourceFolder => f.parent().unwrap_or(Path::new(".")).to_path_buf(),
            Output::Folder(d) => d.clone(),
            Output::DropBar => dropbar_dir.to_path_buf(),
            Output::Ask => return Err(tr("No output folder was chosen.", "저장할 폴더를 고르지 않았어요.").into()),
        };
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dst = unique_dest(&dir, &file_name(f));
        curl(&["--fail", "-o", &dst.to_string_lossy(), src], Some(&cfg))?;
        before += v["input"]["size"].as_u64().unwrap_or(0);
        after += v["output"]["size"].as_u64().unwrap_or(0);
        made.push(dst);
    }
    let saved = if before > 0 { 100 - after * 100 / before } else { 0 };
    let msg = tr(format!("{} image{} compressed, {saved}% smaller", made.len(), if made.len() == 1 { "" } else { "s" }), format!("이미지 {}개를 압축했어요. {saved}% 작아졌어요", made.len()));
    let open = match out {
        Output::DropBar => None,
        _ => made.first().and_then(|p| p.parent()).map(|p| p.to_string_lossy().into_owned()),
    };
    let dropbar = if *out == Output::DropBar { made } else { vec![] };
    Ok(Done { msg, open, dropbar, ..Default::default() })
}

/// action.py `JOIN`: Automator's Combine PDF Pages helper.
const PDF_JOIN: &str = "/System/Library/Automator/Combine PDF Pages.action/Contents/MacOS/join";

/// action.py: only names ending ".pdf" (any case) count; fewer than 2 fails.
fn pdf_inputs(files: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let pdfs: Vec<PathBuf> = files.iter().filter(|p| p.to_string_lossy().to_lowercase().ends_with(".pdf")).cloned().collect();
    if pdfs.len() < 2 { Err(tr("Drag at least two PDFs", "PDF를 두 개 이상 놓으세요").into()) } else { Ok(pdfs) }
}

/// action.py temp copies: `1.pdf`, `2.pdf`…, zero-padded to the digits in the count.
fn numbered_pdf(i: usize, count: usize) -> String {
    format!("{i:0w$}.pdf", w = count.to_string().len())
}

/// action.py output name `Merged-%Y%m%d-%H%M%S-%f.pdf` (`stamp` = "%Y%m%d-%H%M%S").
fn merged_name(stamp: &str, micros: u32) -> String {
    format!("Merged-{stamp}-{micros:06}.pdf")
}

fn find_bytes(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

/// Problem shown on a row of the ordering window (PDFMergeWindowController strings), None when it can be merged.
fn pdf_problem(b: &[u8]) -> Option<&'static str> {
    if !b.starts_with(b"%PDF") {
        return Some(tr("Could not read this PDF", "이 PDF를 읽을 수 없어요"));
    }
    if find_bytes(b, b"/Encrypt").is_some() {
        // shortcut: any encrypted PDF counts as locked unless /P says copying is off (bit 5); an empty user password isn't detected without decrypting — upgrade to PDFKit if that matters.
        return Some(if pdf_permissions(b).is_some_and(|p| p & 0x10 == 0) { tr("This PDF does not allow copying pages", "이 PDF는 페이지 복사를 허용하지 않아요") } else { tr("Password protected – unlock this PDF first", "암호가 걸려 있어요. 먼저 잠금을 해제하세요") });
    }
    // shortcut: pages inside compressed object streams can't be counted, so those PDFs are never marked empty; upgrade to PDFKit to count them.
    if find_bytes(b, b"/ObjStm").is_none() && pdf_page_count(b) == 0 {
        return Some(tr("This PDF has no pages", "이 PDF에는 페이지가 없어요"));
    }
    None
}

/// Number of `/Type /Page` objects (not `/Pages`).
fn pdf_page_count(b: &[u8]) -> usize {
    (0..b.len())
        .filter(|&i| b[i..].starts_with(b"/Type"))
        .filter(|&i| {
            let rest = &b[i + 5..];
            let rest = &rest[rest.iter().take_while(|c| c.is_ascii_whitespace()).count()..];
            rest.starts_with(b"/Page") && !rest.get(5).is_some_and(|c| c.is_ascii_alphanumeric())
        })
        .count()
}

/// The encryption dictionary's `/P` integer; `/P n 0 R` (an annotation's page) is skipped.
fn pdf_permissions(b: &[u8]) -> Option<i64> {
    let s = String::from_utf8_lossy(b);
    s.match_indices("/P").find_map(|(i, _)| {
        let rest = &s[i + 2..];
        if rest.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            return None; // /Page, /Parent, /Prev…
        }
        let mut words = rest.split_whitespace();
        let p = words.next()?.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect::<String>().parse().ok()?;
        if words.nth(1).is_some_and(|w| w.starts_with('R')) {
            return None;
        }
        Some(p)
    })
}

/// Merge PDFs (action.py): copy the PDFs to a temp folder as numbered files, run `join -o <out> …`,
/// remove a partial output on failure. Originals are never touched; the temp folder is always removed.
fn merge_pdfs(pdfs: &[PathBuf], dir: &Path, join: &Path, to_dropbar: bool) -> Result<Done, String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let stamp = Command::new("date").args(["-r", &now.as_secs().to_string(), "+%Y%m%d-%H%M%S"]).output().map_err(|e| e.to_string())?;
    let out = dir.join(merged_name(String::from_utf8_lossy(&stamp.stdout).trim(), now.subsec_micros()));
    let temp = std::env::temp_dir().join(format!("dg-merge-{}-{}", std::process::id(), now.as_nanos()));
    let run = || -> Result<bool, String> {
        std::fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
        let mut numbered = vec![];
        for (i, p) in pdfs.iter().enumerate() {
            let t = temp.join(numbered_pdf(i + 1, pdfs.len()));
            std::fs::copy(p, &t).map_err(|e| format!("{}: {e}", file_name(p)))?;
            numbered.push(t);
        }
        Ok(Command::new(join).arg("-o").arg(&out).args(&numbered).output().is_ok_and(|o| o.status.success()))
    };
    let ok = run();
    let _ = std::fs::remove_dir_all(&temp);
    if !ok? || !out.is_file() {
        let _ = std::fs::remove_file(&out);
        return Err(tr("Merge failed", "병합하지 못했어요").into());
    }
    Ok(Done { msg: tr(format!("Created {}", file_name(&out)), format!("{}을(를) 만들었어요", file_name(&out))), dropbar: if to_dropbar { vec![out] } else { vec![] }, ..Default::default() })
}

// ---------- Korean names for Windows ----------

/// NFC (precomposed) form of a name. macOS hands out 한글 names decomposed (NFD), which Windows and the web show as ㅎㅏㄴㄱㅡㄹ.
#[cfg(target_os = "macos")]
fn nfc(s: &str) -> String {
    use objc2_foundation::NSString;
    // SAFETY: a plain Foundation string conversion.
    unsafe { NSString::from_str(s).precomposedStringWithCanonicalMapping().to_string() }
}

#[cfg(not(target_os = "macos"))]
fn nfc(s: &str) -> String {
    // shortcut: no normalization off macOS, where names are rarely NFD; add the unicode-normalization crate if that changes.
    s.to_string()
}

/// Whether `p`'s exact name bytes are listed in its folder. APFS treats NFD and NFC names as one file, so `exists()` can't tell.
fn listed(p: &Path) -> bool {
    p.parent().and_then(|d| std::fs::read_dir(d).ok()).is_some_and(|r| r.flatten().any(|e| Some(e.file_name().as_os_str()) == p.file_name()))
}

/// Renames `p` (for a folder, everything inside it first) to NFC names. Names whose NFC form another entry already
/// has go to `taken`, failed renames to `failed`.
fn fix_names(p: &Path, fixed: &mut usize, taken: &mut Vec<String>, failed: &mut Vec<String>) {
    if p.is_dir() && !p.is_symlink() {
        let children: Vec<PathBuf> = std::fs::read_dir(p).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        for c in children {
            fix_names(&c, fixed, taken, failed);
        }
    }
    let Some(name) = p.file_name().and_then(|n| n.to_str()) else { return };
    let want = nfc(name);
    if want == name {
        return;
    }
    let to = p.with_file_name(&want);
    if listed(&to) {
        taken.push(want);
        return;
    }
    // A direct rename can be a no-op on a normalization-insensitive volume; then go through a temporary name.
    let ok = (std::fs::rename(p, &to).is_ok() && listed(&to)) || {
        let tmp = unique_dest(p.parent().unwrap_or(Path::new(".")), &format!(".{want}.nfc"));
        std::fs::rename(p, &tmp).is_ok()
            && (std::fs::rename(&tmp, &to).is_ok() || {
                let _ = std::fs::rename(&tmp, p);
                false
            })
    };
    if ok { *fixed += 1 } else { failed.push(want) }
}

fn fix_korean_names(files: &[PathBuf]) -> Done {
    let (mut fixed, mut taken, mut failed) = (0, vec![], vec![]);
    for f in files {
        fix_names(f, &mut fixed, &mut taken, &mut failed);
    }
    let mut msg = match (ko(), fixed) {
        (false, 0) => "Nothing to fix".to_string(),
        (false, 1) => "Fixed 1 name".to_string(),
        (false, n) => format!("Fixed {n} names"),
        (true, 0) => "고칠 이름이 없어요".to_string(),
        (true, n) => format!("{n}개 이름을 고쳤어요"),
    };
    if !taken.is_empty() {
        msg += &tr(" · skipped, name already in use: ", " · 같은 이름이 있어 건너뛰었어요: ");
        msg += &short_label(&taken.join(", "), 60);
    }
    if !failed.is_empty() {
        msg += &tr(" · couldn't rename: ", " · 이름을 바꾸지 못했어요: ");
        msg += &short_label(&failed.join(", "), 60);
    }
    Done { msg, ..Default::default() }
}

/// Mac-only clutter a Windows zip leaves out.
fn zip_junk(name: &str) -> bool {
    matches!(name, ".DS_Store" | "__MACOSX" | "Icon\r") || name.starts_with("._")
}

/// An entry name's bytes and whether it gets the UTF-8 flag (general-purpose bit 11): CP949 bytes without the flag
/// when asked for and every character fits, otherwise NFC UTF-8 with the flag.
fn zip_name(name: &str, cp949: bool) -> (Vec<u8>, bool) {
    let name = nfc(name);
    if cp949 {
        // encoding_rs's EUC-KR is the WHATWG one, i.e. Windows code page 949.
        let (bytes, _, lossy) = encoding_rs::EUC_KR.encode(&name);
        if !lossy {
            return (bytes.into_owned(), false);
        }
    }
    (name.into_bytes(), true)
}

/// `(source, entry name, is folder)` for `p` and everything inside it, leaving out Mac-only files.
fn zip_entries(p: &Path, entry: &str, out: &mut Vec<(PathBuf, String, bool)>) -> std::io::Result<()> {
    if p.is_dir() && !p.is_symlink() {
        out.push((p.to_path_buf(), format!("{entry}/"), true));
        let mut kids = std::fs::read_dir(p)?.map(|e| e.map(|e| e.path())).collect::<std::io::Result<Vec<_>>>()?;
        kids.sort();
        for k in kids {
            let n = file_name(&k);
            if !zip_junk(&n) {
                zip_entries(&k, &format!("{entry}/{n}"), out)?;
            }
        }
    } else if p.is_file() {
        out.push((p.to_path_buf(), entry.to_string(), false));
    }
    Ok(())
}

/// Local time zone offset in seconds, from `date +%z`.
/// shortcut: one offset for every file, so times across a DST change are an hour off; fine for Korea (no DST).
fn utc_offset() -> i64 {
    let z = Command::new("date").arg("+%z").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let n: i64 = z.get(1..).and_then(|v| v.parse().ok()).unwrap_or(0);
    (n / 100 * 3600 + n % 100 * 60) * if z.starts_with('-') { -1 } else { 1 }
}

/// MS-DOS (time, date) fields for a file time; `zone` is seconds east of UTC. Before 1980 becomes 1980-01-01.
fn dos_time(t: std::time::SystemTime, zone: i64) -> (u16, u16) {
    let secs = t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + zone;
    let (days, s) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (H. Hinnant's civil_from_days).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    if y < 1980 {
        return (0, 1 << 5 | 1);
    }
    ((s / 3600 << 11 | s % 3600 / 60 << 5 | s % 60 / 2) as u16, ((y.min(2107) - 1980) << 9 | m << 5 | d) as u16)
}

/// Writes a deflate zip of `entries` to `out`. Sizes and CRCs are patched into each local header after its data.
/// shortcut: no ZIP64, so over 4 GB or 65,535 entries is refused; add ZIP64 records if that's ever needed.
fn write_zip(entries: &[(PathBuf, String, bool)], out: &Path, cp949: bool, progress: &dyn Fn(String, f32)) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let too_big = || std::io::Error::other(tr("Too large for a zip (over 4 GB or 65,535 items)", "zip으로 만들기에 너무 커요(4GB 또는 65,535개 초과)"));
    let n = u16::try_from(entries.len()).map_err(|_| too_big())?;
    let fit = |v: u64| u32::try_from(v).map_err(|_| too_big());
    let zone = utc_offset();
    let mut w = std::io::BufWriter::new(std::fs::File::create(out)?);
    let mut central = vec![];
    for (i, (src, name, dir)) in entries.iter().enumerate() {
        progress(tr(format!("Zipping {}...", short_label(name, 40)), format!("{} 압축하는 중…", short_label(name, 40))), i as f32 / entries.len() as f32);
        let (raw, utf8) = zip_name(name, cp949);
        let (time, date) = dos_time(std::fs::metadata(src)?.modified()?, zone);
        let (flags, method) = (if utf8 { 1u16 << 11 } else { 0 }, if *dir { 0u16 } else { 8 });
        // Fields shared by the local and central headers, from "version needed" to the name length.
        let head = |crc: u32, csize: u32, size: u32| [&20u16.to_le_bytes()[..], &flags.to_le_bytes(), &method.to_le_bytes(), &time.to_le_bytes(), &date.to_le_bytes(), &crc.to_le_bytes(), &csize.to_le_bytes(), &size.to_le_bytes(), &(raw.len() as u16).to_le_bytes()].concat();
        let offset = w.stream_position()?;
        w.write_all(&[&0x0403_4b50u32.to_le_bytes()[..], &head(0, 0, 0), &0u16.to_le_bytes(), &raw].concat())?;
        let (mut crc, mut size, start) = (crc32fast::Hasher::new(), 0u64, w.stream_position()?);
        if !dir {
            let mut enc = flate2::write::DeflateEncoder::new(&mut w, flate2::Compression::default());
            let mut f = std::fs::File::open(src)?;
            let mut buf = vec![0; 1 << 16];
            loop {
                let k = f.read(&mut buf)?;
                if k == 0 {
                    break;
                }
                crc.update(&buf[..k]);
                enc.write_all(&buf[..k])?;
                size += k as u64;
            }
            enc.finish()?;
        }
        let end = w.stream_position()?;
        let head = head(crc.finalize(), fit(end - start)?, fit(size)?);
        w.seek(SeekFrom::Start(offset + 4))?;
        w.write_all(&head)?;
        w.seek(SeekFrom::Start(end))?;
        // Made by MS-DOS (host 0), so the external attributes are DOS ones: 0x10 = folder.
        let attrs: u32 = if *dir { 0x10 } else { 0 };
        central.extend([&0x0201_4b50u32.to_le_bytes()[..], &20u16.to_le_bytes(), &head, &[0; 8], &attrs.to_le_bytes(), &fit(offset)?.to_le_bytes(), &raw].concat());
    }
    let cd_start = fit(w.stream_position()?)?;
    let cd_len = central.len() as u32;
    w.write_all(&central)?;
    w.write_all(&[&0x0605_4b50u32.to_le_bytes()[..], &[0; 4], &n.to_le_bytes(), &n.to_le_bytes(), &cd_len.to_le_bytes(), &cd_start.to_le_bytes(), &[0; 2]].concat())?;
    w.flush()
}

/// Zip for Windows: `files` into "<item>.zip" (one item) or Archive.zip in `dir`; written to a .part file first.
fn zip_for_windows(files: &[PathBuf], dir: &Path, cp949: bool, to_bar: bool, progress: &dyn Fn(String, f32)) -> Result<Done, String> {
    let mut entries = vec![];
    for f in files.iter().filter(|f| !zip_junk(&file_name(f))) {
        zip_entries(f, &file_name(f), &mut entries).map_err(|e| format!("{}: {e}", file_name(f)))?;
    }
    if entries.is_empty() {
        return Err(tr("Nothing to zip", "압축할 항목이 없어요").into());
    }
    let name = if files.len() == 1 { format!("{}.zip", nfc(&file_name(&files[0]))) } else { tr("Archive.zip", "압축.zip").into() };
    let out = unique_dest(dir, &name);
    let part = out.with_extension("zip.part");
    if let Err(e) = write_zip(&entries, &part, cp949, progress).and_then(|_| std::fs::rename(&part, &out)) {
        let _ = std::fs::remove_file(&part);
        return Err(e.to_string());
    }
    let msg = tr(format!("Created {}", file_name(&out)), format!("{}을(를) 만들었어요", file_name(&out)));
    Ok(Done { msg, open: (!to_bar).then(|| dir.to_string_lossy().into_owned()), dropbar: if to_bar { vec![out] } else { vec![] }, ..Default::default() })
}

fn glyph_png(size: u32) -> Vec<u8> {
    use image::ImageEncoder;
    let mut buf = vec![];
    let _ = image::codecs::png::PngEncoder::new(&mut buf).write_image(&glyph_rgba(size), size, size, image::ExtendedColorType::Rgba8);
    buf
}

fn is_app(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "app" || e == "exe")
}

impl App {
    fn new(shot: Option<PathBuf>) -> Self {
        let persist = shot.is_none();
        let (saved, legacy) = if persist { read_store(&store_path(), &legacy_store_path()).map_or((None, false), |(s, l)| (Some(s), l)) } else { (None, false) };
        let parsed: Option<Store> = saved.as_deref().and_then(|s| serde_json::from_str(s).ok());
        let migrate = legacy && parsed.is_some();
        let store = parsed.unwrap_or_else(|| {
            // An unreadable saved file is kept aside instead of being overwritten.
            if saved.is_some() && !legacy {
                let _ = std::fs::copy(store_path(), store_path().with_extension("json.bak"));
            }
            default_store()
        });
        let app = App {
            store,
            persist,
            task: Arc::default(),
            pending: vec![],
            pending_from_bar: false,
            add_menu: None,
            editing: None,
            save_text: None,
            rename: None,
            note: None,
            shortcuts: None,
            note_folders: None,
            shorten: None,
            shortio_ask: None,
            imgbb_ask: None,
            merge: None,
            dragged_out: Arc::default(),
            conflict: None,
            dropbar_open: false,
            dropbar_text: String::new(),
            settings_open: false,
            recording: false,
            hk: None,
            notice: None,
            shot,
            frame: 0,
            rects: vec![],
            sized_to: None,
            keys: Default::default(),
            icons: Default::default(),
        };
        // First run under the new name: keep the old yards by saving them at the new path (the old file stays).
        if migrate {
            app.write_store();
        }
        app
    }

    /// An action whose required key isn't in the Keychain draws as an outlined bullet.
    fn missing_key(&mut self, k: &Kind) -> bool {
        let (Kind::AmazonS3 { secret_id, .. } | Kind::ShortIo { secret_id, .. } | Kind::ImgBB { secret_id, .. } | Kind::Tinify { secret_id, .. }) = k else {
            return false;
        };
        !*self.keys.entry(secret_id.clone()).or_insert_with(|| secret_get(secret_id).is_some())
    }

    /// The Finder icon of a folder or app tile, loaded once.
    fn icon(&mut self, ctx: &egui::Context, k: &Kind) -> Option<egui::TextureId> {
        let (Kind::Folder { path } | Kind::App { path }) = k else {
            return None;
        };
        // 256 px covers the largest bullet (150 pt icon size) on a 2x screen.
        let tex = self.icons.entry(path.clone()).or_insert_with(|| system_icon(path, 256).map(|img| ctx.load_texture(path.to_string_lossy(), img, egui::TextureOptions::LINEAR)));
        tex.as_ref().map(|t| t.id())
    }

    fn columns(&mut self) -> usize {
        let g = self.grid();
        // Special row: one Siding + one more (the +1 in calculateNumColumnsAndRows...), here Add to Yard.
        columns_for(g.cols, 2, &[g.folders.len(), g.actions.len()])
    }

    /// The window that shows the whole yard, or, when that's taller than `max_h`, only whole rows (the rest scrolls),
    /// so the status band never cuts through a row's names.
    fn window_size(&mut self, max_h: f32) -> Vec2 {
        let cols = self.columns();
        let g = self.grid();
        let pitch = g.icon_size + ROW_EXTRA;
        // Bottom edge of each row; rows round up (roundsd ceil in 0x100035f0b).
        let mut y = FIRST_ROW_TOP + pitch;
        let mut row_ends = vec![y];
        for (_, _, idx) in sections(g) {
            y += SECTION_HEAD;
            for _ in 0..idx.len().div_ceil(cols) {
                y += pitch;
                row_ends.push(y);
            }
        }
        let width = grid_width(g.icon_size, cols) * DESIGN_SCALE + if self.dropbar_open { 230.0 } else { 0.0 };
        // Top band 48, status band 52.
        let bands = 48.0 + 52.0;
        let body = if bands + y + 8.0 <= max_h { y + 8.0 } else { row_ends.iter().rev().copied().find(|e| bands + e <= max_h).unwrap_or(row_ends[0]) };
        Vec2::new(width.max(MIN_GRID_WIDTH), bands + body)
    }

    fn write_store(&self) {
        if !self.persist {
            return;
        }
        let p = store_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(s) = serde_json::to_string_pretty(&self.store) {
            // Write then rename so a crash mid-write never loses the grid.
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(tmp, p);
            }
        }
    }

    fn grid(&mut self) -> &mut Grid {
        let i = self.store.selected.min(self.store.grids.len() - 1);
        &mut self.store.grids[i]
    }

    fn tiles(&mut self, s: Section) -> &mut Vec<Tile> {
        let g = self.grid();
        match s {
            Section::Folders => &mut g.folders,
            Section::Actions => &mut g.actions,
        }
    }

    fn start_task(&self, ctx: &egui::Context, label: String, files: Vec<PathBuf>, op: Op) {
        let task = self.task.clone();
        let ctx = ctx.clone();
        let sound = self.store.play_sounds;
        let dropbar_dir = siding_dir();
        *task.lock().unwrap() = Task { label, progress: Some(0.0), running: true, ..Default::default() };
        std::thread::spawn(move || {
            let total = files.len().max(1) as f32;
            let mut err = None;
            let mut made: Vec<PathBuf> = vec![];
            for (i, f) in files.iter().enumerate() {
                let r: Result<(), String> = match &op {
                    Op::Trash(d) => std::fs::create_dir_all(d).and_then(|_| move_item(f, &unique_dest(d, &file_name(f)))).map_err(|e| e.to_string()),
                    Op::Transfer { dest, targets, move_files, .. } => {
                        let to = &targets[i];
                        // filecopy.rb progress line: Moving “file” to “folder”.
                        task.lock().unwrap().label = match (ko(), *move_files) {
                            (false, m) => format!("{} “{}” to “{}”", if m { "Moving" } else { "Copying" }, file_name(f), file_name(dest)),
                            (true, m) => format!("“{}”을(를) “{}”(으)로 {} 중…", file_name(f), file_name(dest), if m { "옮기는" } else { "복사하는" }),
                        };
                        transfer(f, to, *move_files).map(|_| made.push(to.clone())).map_err(|e| e.to_string())
                    }
                    Op::StripGps => strip_gps(f),
                    Op::Image { size, format, quality, out, keep_icc } => {
                        // Replacing in place keeps the file's own format; never write PNG bytes under another extension.
                        match format.or_else(|| image_format_of(f)).or(out.is_some().then_some(ImgFormat::Png)) {
                            None => Err(tr("not a JPG, PNG, TIFF or WEBP image", "JPG, PNG, TIFF, WEBP 이미지가 아니에요").into()),
                            Some(fmt) => {
                                let name = Path::new(&file_name(f)).with_extension(fmt.ext()).to_string_lossy().into_owned();
                                let dst = match out {
                                    None => Ok(f.clone()),
                                    Some(Output::SourceFolder) => Ok(unique_dest(f.parent().unwrap_or(Path::new(".")), &name)),
                                    Some(Output::Folder(d)) => Ok(unique_dest(d, &name)),
                                    Some(Output::DropBar) => std::fs::create_dir_all(&dropbar_dir).map(|_| unique_dest(&dropbar_dir, &name)).map_err(|e| e.to_string()),
                                    Some(Output::Ask) => Err(tr("No output folder was chosen.", "저장할 폴더를 고르지 않았어요.").into()),
                                };
                                dst.and_then(|dst| write_image(f, &dst, *size, fmt, *quality, *keep_icc).map(|_| made.push(dst)))
                            }
                        }
                    }
                };
                if let Err(e) = r {
                    err = Some(format!("{}: {e}", file_name(f)));
                    break;
                }
                task.lock().unwrap().progress = Some((i + 1) as f32 / total);
                ctx.request_repaint();
            }
            let mut t = task.lock().unwrap();
            t.running = false;
            let folder_msg = |d: &Path| (tr(format!("Click here to open the '{}' folder", short_folder(d)), format!("여기를 클릭하면 ‘{}’ 폴더를 열어요", short_folder(d))), Some(d.to_path_buf()));
            let n = made.len();
            let finished = match &op {
                Op::Transfer { dest: d, .. } | Op::Image { out: Some(Output::Folder(d)), .. } => folder_msg(d),
                Op::Trash(_) => (tr("Moved to Trash", "휴지통으로 옮겼어요").into(), None),
                Op::Image { out: Some(Output::DropBar), .. } => (tr(format!("{n} image{} added to the Siding", if n == 1 { "" } else { "s" }), format!("이미지 {n}개를 대기선에 넣었어요")), None),
                Op::Image { out: Some(Output::SourceFolder), .. } => (tr(format!("{n} image{} saved next to the original", if n == 1 { "" } else { "s" }), format!("이미지 {n}개를 원본 옆에 저장했어요")), made.first().and_then(|p| p.parent()).map(Path::to_path_buf)),
                Op::Image { out: None, .. } => (tr("Image metadata removed", "이미지 메타데이터를 제거했어요").into(), None),
                Op::Image { out: Some(Output::Ask), .. } => (tr("No output folder was chosen.", "저장할 폴더를 고르지 않았어요.").into(), None),
                Op::StripGps => (tr("GPS location removed", "GPS 위치를 제거했어요").into(), None),
            };
            if let Op::Transfer { open_after: true, .. } = &op {
                for p in &made {
                    open_path(&p.to_string_lossy());
                }
            }
            // Images already made go to the Siding even if a later file failed.
            if let Op::Image { out: Some(Output::DropBar), .. } = &op {
                t.to_dropbar = made;
            }
            match err {
                Some(e) => t.error = Some(e),
                None => {
                    t.finished = Some(finished);
                    if sound {
                        play_done_sound();
                    }
                }
            }
            ctx.request_repaint();
        });
    }

    /// Runs one background job (uploads, scripts). `progress(label, Some(percent))`; `Some(None)` = indeterminate.
    fn spawn_job(&self, ctx: &egui::Context, label: String, job: impl FnOnce(&dyn Fn(Option<String>, Option<Option<f32>>)) -> Result<Done, String> + Send + 'static) {
        let task = self.task.clone();
        let ctx = ctx.clone();
        let sound = self.store.play_sounds;
        *task.lock().unwrap() = Task { label, progress: Some(0.0), running: true, ..Default::default() };
        std::thread::spawn(move || {
            let progress = |label: Option<String>, p: Option<Option<f32>>| {
                let mut t = task.lock().unwrap();
                if let Some(l) = label {
                    t.label = l;
                }
                if let Some(p) = p {
                    t.progress = p;
                }
                ctx.request_repaint();
            };
            let r = job(&progress);
            let mut t = task.lock().unwrap();
            t.running = false;
            match r {
                Ok(d) => {
                    t.finished = Some((d.msg, d.open.map(PathBuf::from)));
                    t.clipboard = d.clipboard;
                    t.to_dropbar = d.dropbar;
                    if sound {
                        play_done_sound();
                    }
                }
                Err(e) => t.error = Some(e),
            }
            ctx.request_repaint();
        });
    }

    /// Move/copy (optionally under new names). Items already at their target are left alone
    /// (filecopy.rb); if any target exists, ask Replace / Skip / Stop first.
    fn begin_transfer(&mut self, ctx: &egui::Context, files: Vec<PathBuf>, dest: PathBuf, names: Option<Vec<String>>, move_files: bool, open_after: bool) {
        let jobs: Vec<(PathBuf, PathBuf)> = files
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                let t = dest.join(names.as_ref().map_or_else(|| file_name(&f), |n| n[i].clone()));
                (f, t)
            })
            .filter(|(f, t)| f != t)
            .collect();
        self.conflict = Some(Conflict { dest, jobs, at: 0, apply_all: false, move_files, open_after });
        self.resolve_conflicts(ctx);
    }

    /// Advance past targets that are free; start the task once no question is left.
    fn resolve_conflicts(&mut self, ctx: &egui::Context) {
        let Some(mut c) = self.conflict.take() else { return };
        while c.at < c.jobs.len() && !c.jobs[c.at].1.exists() {
            c.at += 1;
        }
        if c.at < c.jobs.len() {
            self.conflict = Some(c);
            return;
        }
        if c.jobs.is_empty() {
            return;
        }
        let label = if c.move_files { tr("Moving files...", "파일을 옮기는 중…") } else { tr("Copying files...", "파일을 복사하는 중…") };
        let (files, targets) = c.jobs.into_iter().unzip();
        self.start_task(ctx, label.into(), files, Op::Transfer { dest: c.dest, targets, move_files: c.move_files, open_after: c.open_after });
    }

    /// Run a tile: `files` empty means it was clicked, otherwise items were dropped on it.
    fn activate(&mut self, ctx: &egui::Context, target: Target, files: Vec<PathBuf>, copy_mod: bool) {
        let (s, i) = match target {
            Target::DropBar => {
                if files.is_empty() {
                    self.dropbar_open = !self.dropbar_open;
                } else {
                    let n = files.len();
                    let first = display_name(&files[0]);
                    // addItemsToDropbar:title:name: (0x100074a3c) appends after the existing items with no duplicate check.
                    self.grid().dropbar.extend(files.into_iter().map(Item::File));
                    self.dropbar_open = true;
                    self.notice = Some(match (ko(), n) {
                        (false, 1) => format!("{first} has been added to the Siding"),
                        (false, 2) => format!("{first} and 1 other have been added to the Siding"),
                        (false, _) => format!("{first} and {} others have been added to the Siding", n - 1),
                        (true, 1) => format!("{first}을(를) 대기선에 넣었어요"),
                        (true, _) => format!("{first} 외 {}개를 대기선에 넣었어요", n - 1),
                    });
                    self.write_store();
                }
                return;
            }
            Target::Add(s) => {
                if files.is_empty() {
                    return;
                }
                for f in files {
                    // A dropped .dzbundle becomes a custom action named by its "# Name:" header.
                    if f.extension().is_some_and(|e| e == "dzbundle") {
                        let name = bundle_value(&f, "Name").unwrap_or_else(|| file_name(&f).trim_end_matches(".dzbundle").to_string());
                        self.tiles(Section::Actions).push(Tile { name, kind: Kind::Script { bundle: f } });
                        continue;
                    }
                    let name = display_name(&f);
                    let kind = if is_app(&f) { Kind::App { path: f } } else if f.is_dir() { Kind::Folder { path: f } } else { Kind::OpenFile { file: f } };
                    let s2 = if matches!(kind, Kind::OpenFile { .. }) { Section::Actions } else { s };
                    self.tiles(s2).push(Tile { name, kind });
                }
                self.write_store();
                return;
            }
            Target::Tile(s, i) => (s, i),
        };
        let Some(tile) = self.tiles(s).get(i).cloned() else { return };
        if files.is_empty() {
            match &tile.kind {
                Kind::Folder { path } | Kind::MoveFiles { dest: path } | Kind::CopyFiles { dest: path } => open_path(&path.to_string_lossy()),
                Kind::App { path } | Kind::OpenApplication { app: path } | Kind::OpenFile { file: path } => open_path(&path.to_string_lossy()),
                Kind::OpenUrl { url } => {
                    if let Some(u) = resolve_url(url) {
                        open_path(&u)
                    }
                }
                Kind::MoveToTrash => {
                    if let Some(t) = trash_dir() {
                        open_path(&t.to_string_lossy())
                    }
                }
                Kind::SaveText { dest } => self.save_text = Some((dest.clone(), String::new(), String::new())),
                Kind::RenameFiles { dest, .. } | Kind::ResizeImages { out: Output::Folder(dest), .. } | Kind::ConvertImages { out: Output::Folder(dest), .. } => open_path(&dest.to_string_lossy()),
                Kind::ResizeImages { out: Output::DropBar, .. } | Kind::ConvertImages { out: Output::DropBar, .. } => self.dropbar_open = true,
                Kind::ResizeImages { .. } | Kind::ConvertImages { .. } | Kind::RemoveImageMetadata { .. } => self.notice = Some(tr(format!("Drop images on {} to use it.", tile.name), format!("{}에 이미지를 놓아 사용하세요.", tile.name))),
                Kind::RunShortcut { name } => self.notice = Some(run_shortcut(name, &[])),
                Kind::CreateNote { folder } => self.note = Some((folder.clone(), String::new())),
                Kind::Imgur { .. } => open_path("https://imgur.com"),
                Kind::AmazonS3 { root_url, .. } | Kind::SftpUpload { root_url, .. } if !root_url.trim().is_empty() => open_path(root_url.trim()),
                Kind::AmazonS3 { .. } | Kind::SftpUpload { .. } => self.notice = Some(tr(format!("Drop files on {} to upload them.", tile.name), format!("{}에 파일을 놓으면 올라가요.", tile.name))),
                Kind::ShortenUrl { secret_id } => {
                    let text = read_clipboard();
                    match normalize_short_url(&text) {
                        None => self.notice = Some(tr("No valid URL on clipboard to shorten", "클립보드에 줄일 수 있는 URL이 없어요").into()),
                        Some(u) if is_tinyurl(&u) => self.shorten_now(ctx, u, secret_id.clone()),
                        // shortener.rb asks before shortening a clicked (clipboard) URL.
                        Some(u) => self.shorten = Some((u, secret_id.clone())),
                    }
                }
                Kind::ShortIo { domain, secret_id } => {
                    let Some(key) = secret_get(secret_id) else {
                        // Wording is ours (Tinify/ImgBB style); the original's text isn't in the bundle.
                        self.notice = Some(tr("You must enter a Short.io API Key for this action.\n\nGet your API key from:\nhttps://app.short.io/settings/integrations/api-key", "이 액션에 Short.io API 키를 입력해야 해요.\n\nAPI 키 받는 곳:\nhttps://app.short.io/settings/integrations/api-key").into());
                        return;
                    };
                    let text = read_clipboard();
                    if shortio_valid_url(&text) {
                        self.shortio_ask = Some((text, domain.clone(), key));
                    } else {
                        self.notice = Some(tr("Invalid URL", "올바른 URL이 아니에요").into());
                    }
                }
                // AirDrop.app inside Finder (string 0x100832fc7).
                Kind::AirDrop => open_path("/System/Library/CoreServices/Finder.app/Contents/Applications/AirDrop.app"),
                Kind::Script { bundle } => self.run_bundle(ctx, &tile.name, bundle.clone(), vec![], copy_mod),
                Kind::RunAppleScript { source, drags: false } => {
                    let source = source.clone();
                    self.spawn_job(ctx, running(&tile.name), move |_| run_applescript(&source, &[]).map(|out| Done { msg: if out.is_empty() { tr("Done", "완료했어요").into() } else { out }, ..Default::default() }));
                }
                Kind::InstallApplication { main_folder, .. } => open_path(if *main_folder { "/Applications".into() } else { home().join("Applications").to_string_lossy().into_owned() }.as_str()),
                Kind::ImgBB { .. } => open_path("https://imgbb.com"),
                Kind::Tinify { out: Output::Folder(d), .. } | Kind::MergePdfs { out: Output::Folder(d) } | Kind::ZipForWindows { out: Output::Folder(d), .. } => open_path(&d.to_string_lossy()),
                Kind::Tinify { out: Output::DropBar, .. } | Kind::MergePdfs { out: Output::DropBar } | Kind::ZipForWindows { out: Output::DropBar, .. } => self.dropbar_open = true,
                Kind::CopyPath { .. } | Kind::RunAppleScript { .. } | Kind::Tinify { .. } | Kind::MergePdfs { .. } | Kind::FixKoreanNames | Kind::ZipForWindows { .. } => {
                    self.notice = Some(tr(format!("Drop files on {} to use it.", tile.name), format!("{}에 파일을 놓아 사용하세요.", tile.name)))
                }
            }
            return;
        }
        match &tile.kind {
            Kind::Folder { path } | Kind::MoveFiles { dest: path } => self.begin_transfer(ctx, files, path.clone(), None, !copy_mod, false),
            Kind::CopyFiles { dest } => self.begin_transfer(ctx, files, dest.clone(), None, false, false),
            Kind::App { path } | Kind::OpenApplication { app: path } => open_with(path, &files),
            Kind::MoveToTrash => match trash_dir() {
                Some(t) => self.start_task(ctx, tr("Moving to Trash...", "휴지통으로 옮기는 중…").into(), files, Op::Trash(t)),
                None => self.notice = Some(tr("Move to Trash isn't available on this system.", "이 시스템에서는 휴지통으로 이동할 수 없어요.").into()),
            },
            Kind::OpenFile { file } => open_path(&file.to_string_lossy()),
            Kind::OpenUrl { url } => {
                if let Some(u) = resolve_url(url) {
                    open_path(&u)
                }
            }
            Kind::SaveText { .. } => self.notice = Some(tr("Save Text handles text, not files. Click it to type text.", "텍스트 저장은 파일이 아닌 텍스트용이에요. 클릭해서 텍스트를 입력하세요.").into()),
            Kind::RenameFiles { .. } => {
                let names = files.iter().map(|f| file_name(f)).collect();
                self.rename = Some((tile.kind.clone(), files, names));
            }
            Kind::ResizeImages { width, height, format, quality, out } => {
                let op = Op::Image { size: Some((*width, *height)), format: *format, quality: full_quality(*quality), out: Some(out.clone()), keep_icc: true };
                self.start_task(ctx, tr("Resizing images...", "이미지 크기를 조절하는 중…").into(), files, op);
            }
            Kind::ConvertImages { format, quality, out } => {
                let op = Op::Image { size: None, format: Some(*format), quality: full_quality(*quality), out: Some(out.clone()), keep_icc: true };
                self.start_task(ctx, tr(format!("Converting images to {}...", format.label()), format!("이미지를 {}(으)로 변환하는 중…", format.label())), files, op);
            }
            Kind::RemoveImageMetadata { gps_only: true, .. } => self.start_task(ctx, tr("Removing GPS location...", "GPS 위치를 제거하는 중…").into(), files, Op::StripGps),
            Kind::RemoveImageMetadata { keep_icc, .. } => self.start_task(ctx, tr("Removing metadata...", "메타데이터를 제거하는 중…").into(), files, Op::Image { size: None, format: None, quality: 100, out: None, keep_icc: *keep_icc }),
            Kind::RunShortcut { name } => self.notice = Some(run_shortcut(name, &files)),
            Kind::CreateNote { folder } => {
                let body = files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join("\n");
                self.note = Some((folder.clone(), body));
            }
            Kind::Imgur { client_id } => {
                let (id, temp) = (client_id.clone(), support_dir().join("Temp"));
                // Option held: the image page link instead of the direct image link.
                self.spawn_job(ctx, tr("Uploading to Imgur...", "Imgur에 올리는 중…").into(), move |_| upload_imgur(&id, &files, copy_mod, &temp));
            }
            Kind::AmazonS3 { server, bucket, access_key, folder, root_url, secret_id } => {
                let Some(secret) = secret_get(secret_id) else {
                    self.notice = Some(tr("Set the Secret Access Key in this action's settings first.", "먼저 이 액션의 설정에서 Secret Access Key를 입력하세요.").into());
                    return;
                };
                let (server, bucket, key, folder, root) = (server.clone(), bucket.clone(), access_key.clone(), folder.clone(), root_url.clone());
                self.spawn_job(ctx, tr("Connecting to Amazon S3...", "Amazon S3에 연결하는 중…").into(), move |p| upload_s3(&server, &bucket, &key, &secret, &folder, &root, &files, &|l, f| p(Some(l), Some(Some(f)))));
            }
            Kind::SftpUpload { host, port, user, remote_path, root_url, key_file, secret_id } => {
                let (host, port, user, remote, root, key, sid, temp) = (host.clone(), *port, user.clone(), remote_path.clone(), root_url.clone(), key_file.clone(), secret_id.clone(), support_dir().join("Temp"));
                self.spawn_job(ctx, tr("Connecting...", "연결하는 중…").into(), move |p| upload_sftp(&host, port, &user, &remote, &root, &key, &sid, &files, copy_mod, &temp, &|l, f| p(Some(l), Some(Some(f)))));
            }
            Kind::ShortenUrl { .. } | Kind::ShortIo { .. } => {
                self.notice = Some(tr(format!("{} works on web addresses: copy one, then click the tile.", tile.kind.title()), format!("{}은(는) 웹 주소에 써요. 주소를 복사한 뒤 타일을 클릭하세요.", tile.kind.title())))
            }
            Kind::AirDrop => {
                if let Err(e) = airdrop(&files) {
                    self.notice = Some(tr(format!("Error launching AirDrop: {e}"), format!("AirDrop을 열지 못했어요: {e}")));
                }
            }
            Kind::Script { bundle } => self.run_bundle(ctx, &tile.name, bundle.clone(), files, copy_mod),
            Kind::CopyPath { quotes } => {
                ctx.copy_text(copy_paths(&files, *quotes));
                self.notice = Some(match (ko(), files.len()) {
                    (false, 1) => "Path copied to clipboard".into(),
                    (false, n) => format!("{n} paths copied to clipboard"),
                    (true, n) => format!("경로 {n}개를 클립보드에 복사했어요"),
                });
            }
            Kind::RunAppleScript { source, drags: true } => {
                let source = source.clone();
                self.spawn_job(ctx, running(&tile.name), move |_| run_applescript(&source, &files).map(|out| Done { msg: if out.is_empty() { tr("Done", "완료했어요").into() } else { out }, ..Default::default() }));
            }
            Kind::RunAppleScript { .. } => self.notice = Some(tr(format!("{} runs when clicked.", tile.name), format!("{}은(는) 클릭하면 실행돼요.", tile.name))),
            Kind::InstallApplication { main_folder, trash_source } => {
                let (main, trash, temp) = (*main_folder, *trash_source, support_dir().join("Temp"));
                self.spawn_job(ctx, tr("Installing...", "설치하는 중…").into(), move |p| {
                    let mut last = Done::default();
                    for f in &files {
                        last = install_app(f, &apps_folder(main), trash, &temp, &|l, v| p(Some(l), Some(Some(v))))?;
                    }
                    Ok(last)
                });
            }
            Kind::ImgBB { secret_id, auto_delete, interval } => {
                let Some(key) = secret_get(secret_id) else {
                    self.notice = Some(tr("You must enter a ImgBB API Key for this action.\n\nYou can get a free API key at https://api.imgbb.com", "이 액션에 ImgBB API 키를 입력해야 해요.\n\nhttps://api.imgbb.com 에서 무료로 받을 수 있어요.").into());
                    return;
                };
                match auto_delete {
                    1 => self.imgbb_ask = Some((key, files, *interval)),
                    2 => self.imgbb_upload(ctx, key, files, Some(*interval)),
                    _ => self.imgbb_upload(ctx, key, files, None),
                }
            }
            Kind::Tinify { secret_id, out } => {
                let Some(key) = secret_get(secret_id) else {
                    self.notice = Some(tr("You must enter a Tinify API Key for this action.\n\nYou can get a free API key at https://tinypng.com/developers", "이 액션에 Tinify API 키를 입력해야 해요.\n\nhttps://tinypng.com/developers 에서 무료로 받을 수 있어요.").into());
                    return;
                };
                let mut out = out.clone();
                if out == Output::Ask {
                    match rfd::FileDialog::new().set_title(tr("Choose a folder for the compressed images", "압축한 이미지를 저장할 폴더를 고르세요")).pick_folder() {
                        Some(d) => out = Output::Folder(d),
                        None => return,
                    }
                }
                let bar = siding_dir();
                self.spawn_job(ctx, tr("Compressing images...", "이미지를 압축하는 중…").into(), move |p| tinify(&key, &files, &out, &bar, &|l, v| p(Some(l), Some(Some(v)))));
            }
            // action.py dragged(): keep the PDFs, then the ordering window (dz.order_pdfs) before anything is written.
            Kind::MergePdfs { out } => match pdf_inputs(&files) {
                Ok(pdfs) => {
                    let rows = pdfs.into_iter().map(|p| (p.clone(), pdf_problem(&std::fs::read(&p).unwrap_or_default()))).collect();
                    self.merge = Some((rows, None, out.clone()));
                }
                Err(e) => self.notice = Some(e),
            },
            Kind::FixKoreanNames => self.spawn_job(ctx, tr("Fixing Korean filenames...", "한글 파일명을 고치는 중…").into(), move |_| Ok(fix_korean_names(&files))),
            Kind::ZipForWindows { cp949, out } => {
                let Some(dir) = self.output_dir(&files[0], out, tr("Choose a folder to save the zip to.", "압축 파일을 저장할 폴더를 고르세요.")) else { return };
                let (cp949, to_bar) = (*cp949, *out == Output::DropBar);
                self.spawn_job(ctx, tr("Zipping for Windows...", "Windows용으로 압축하는 중…").into(), move |p| zip_for_windows(&files, &dir, cp949, to_bar, &|l, v| p(Some(l), Some(Some(v)))));
            }
        }
    }

    /// action.py after the ordering window: pick the output folder, then merge on a background job.
    fn merge_now(&mut self, ctx: &egui::Context, files: Vec<PathBuf>, out: Output) {
        let Some(dir) = self.output_dir(&files[0], &out, tr("Choose a folder to save the merged PDF to.", "병합한 PDF를 저장할 폴더를 고르세요.")) else { return };
        let to_bar = out == Output::DropBar;
        self.spawn_job(ctx, tr("Merging PDFs...", "PDF를 병합하는 중…").into(), move |p| {
            p(None, Some(None)); // dz.determinate(False)
            merge_pdfs(&files, &dir, Path::new(PDF_JOIN), to_bar)
        });
    }

    /// Where an action's output goes (Output option; same folder = next to `first`). None when the person cancelled
    /// the folder question or the folder can't be used (a notice says why).
    fn output_dir(&mut self, first: &Path, out: &Output, ask_title: &str) -> Option<PathBuf> {
        let dir = match out {
            Output::SourceFolder => first.parent().unwrap_or(Path::new(".")).to_path_buf(),
            Output::Ask => rfd::FileDialog::new().set_title(ask_title).pick_folder()?,
            Output::Folder(d) if d.as_os_str().is_empty() => {
                self.notice = Some(tr("Choose an output folder in this action's options", "이 액션의 옵션에서 저장할 폴더를 고르세요").into());
                return None;
            }
            Output::Folder(d) => d.clone(),
            Output::DropBar => {
                let _ = std::fs::create_dir_all(siding_dir());
                siding_dir()
            }
        };
        if !dir.is_dir() {
            self.notice = Some(tr("The output folder is not available", "저장할 폴더를 사용할 수 없어요").into());
            return None;
        }
        Some(dir)
    }

    fn imgbb_upload(&self, ctx: &egui::Context, key: String, files: Vec<PathBuf>, expiration: Option<u32>) {
        self.spawn_job(ctx, tr("Uploading to ImgBB...", "ImgBB에 올리는 중…").into(), move |p| upload_imgbb(&key, &files, expiration, &|l, v| p(Some(l), Some(Some(v)))));
    }

    fn shortio_now(&self, ctx: &egui::Context, url: String, domain: String, key: String) {
        self.spawn_job(ctx, tr("Getting shortened URL...", "짧은 URL을 받는 중…").into(), move |_| shortio(&domain, &key, &url));
    }

    fn shorten_now(&self, ctx: &egui::Context, url: String, secret_id: String) {
        let label = if is_tinyurl(&url) { tr("Getting expanded URL...", "원래 URL을 받는 중…") } else { tr("Getting shortened URL...", "짧은 URL을 받는 중…") };
        self.spawn_job(ctx, label.into(), move |_| tiny_url(&url, secret_get(&secret_id)));
    }

    fn run_bundle(&self, ctx: &egui::Context, name: &str, bundle: PathBuf, files: Vec<PathBuf>, option_key: bool) {
        let support = support_dir().join("Action Support").join(file_name(&bundle));
        self.spawn_job(ctx, running(name), move |p| run_script(&bundle, &files, option_key, &support, p));
    }
}

fn support_dir() -> PathBuf {
    store_path().parent().map(Path::to_path_buf).unwrap_or_default()
}

/// A quality of 0 means "not set" and becomes 100 (ConvertImages setup 0x100059916).
fn full_quality(q: u8) -> u8 {
    if q == 0 { 100 } else { q.min(100) }
}

/// Run Shortcut (0x100149580 → 0x100149a40): check the name is in `shortcuts list` first, then run
/// `/usr/bin/shortcuts run <name>` once, with every dropped file after `--input-path`. Returns the status message.
fn run_shortcut(name: &str, files: &[PathBuf]) -> String {
    let list = list_shortcuts();
    if list.is_empty() {
        return tr("Could not retrieve available shortcuts. Please try again.", "단축어 목록을 가져오지 못했어요. 다시 시도해 주세요.").into();
    }
    if !list.iter().any(|s| s == name) {
        return tr(format!("{name} could not be found.\nThe shortcut may have been renamed or deleted."), format!("{name}을(를) 찾을 수 없어요.\n단축어 이름이 바뀌었거나 삭제되었을 수 있어요."));
    }
    let mut c = Command::new("/usr/bin/shortcuts");
    c.arg("run").arg(name).stdin(std::process::Stdio::null());
    if !files.is_empty() {
        c.arg("--input-path").args(files);
    }
    match c.spawn() {
        Ok(_) => running(name),
        Err(e) => e.to_string(),
    }
}

fn running(name: &str) -> String {
    tr(format!("Running {name}..."), format!("{name} 실행 중…"))
}

/// Copy/move `src` to `dst`. If `dst` exists the person chose Replace: the old item is set aside and
/// deleted only once the new one is in place (fc removes it first; this keeps it if the copy fails).
fn transfer(src: &Path, dst: &Path, move_files: bool) -> std::io::Result<()> {
    let run = || if move_files { move_item(src, dst) } else { copy_recursive(src, dst) };
    if !dst.exists() {
        return run();
    }
    let old = unique_dest(dst.parent().unwrap_or(Path::new(".")), &format!(".{}.replaced", file_name(dst)));
    std::fs::rename(dst, &old)?;
    let remove = |p: &Path| if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
    match run() {
        Ok(()) => {
            let _ = remove(&old);
            Ok(())
        }
        Err(e) => {
            if dst.exists() {
                let _ = remove(dst);
            }
            let _ = std::fs::rename(&old, dst);
            Err(e)
        }
    }
}

/// A copy/move waiting on the replace question (fc ReplaceDialogView: Replace / Skip / Stop, "apply to all").
struct Conflict {
    dest: PathBuf,
    jobs: Vec<(PathBuf, PathBuf)>,
    at: usize,
    apply_all: bool,
    move_files: bool,
    open_after: bool,
}

enum Op {
    Trash(PathBuf),
    /// Move/Copy/Rename: `targets[i]` is where file i goes.
    Transfer { dest: PathBuf, targets: Vec<PathBuf>, move_files: bool, open_after: bool },
    /// Resize/convert/strip. `out: None` replaces the original file in place.
    Image { size: Option<(u32, u32)>, format: Option<ImgFormat>, quality: u8, out: Option<Output>, keep_icc: bool },
    StripGps,
}

// ---------- drawing (design D, "line signage": .impeccable/decision/v-d.html) ----------

/// One theme's colours. Bands are the solid top and status bars; `name` is the secondary neutral for tile names.
struct Pal {
    ground: Color32,
    sign: Color32,
    edge: Color32,
    ink: Color32,
    muted: Color32,
    rule: Color32,
    name: Color32,
    folder: Color32,
    app_bg: Color32,
    pill: (Color32, Color32),
    control: Color32,
    selection: Color32,
    error: Color32,
    band_error: Color32,
    /// Files, Upload, Images, Apps, System (`Line as usize`).
    lines: [Color32; 5],
}

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

const LIGHT: Pal = Pal {
    ground: rgb(0xF3F2EE), sign: rgb(0x141414), edge: rgb(0x141414), ink: rgb(0x1B1B1A), muted: rgb(0x9A9893), rule: rgb(0xD9D7D1),
    name: rgb(0x5E5D59), folder: rgb(0x7FB2E5), app_bg: rgb(0xFFFFFF), pill: (rgb(0xFFFFFF), rgb(0x141414)),
    control: rgb(0xE6E4DE), selection: rgb(0xC9D5EC), error: rgb(0xB3261E), band_error: rgb(0xFF8A7A),
    lines: [rgb(0x1F8A4C), rgb(0x1D4FA8), rgb(0xE2562B), rgb(0x7A4FB0), rgb(0x4A4945)],
};

const DARK: Pal = Pal {
    ground: rgb(0x121211), sign: rgb(0x2B2B29), edge: rgb(0x3A3A37), ink: rgb(0xECEBE7), muted: rgb(0x6E6C67), rule: rgb(0x2E2E2C),
    name: rgb(0xA9A7A1), folder: rgb(0x5C8FC4), app_bg: rgb(0x262624), pill: (rgb(0xECEBE7), rgb(0x121211)),
    control: rgb(0x262624), selection: rgb(0x2A3F66), error: rgb(0xFF7A6B), band_error: rgb(0xFF8A7A),
    lines: [rgb(0x2FA563), rgb(0x3A6FD0), rgb(0xF06A3F), rgb(0x9469CC), rgb(0x5E5D58)],
};

fn pal(dark: bool) -> &'static Pal {
    if dark { &DARK } else { &LIGHT }
}

/// egui visuals from the palette so windows, dialogs and menus share the grid's ground, ink and rules.
fn visuals(pal: &Pal, dark: bool) -> egui::Visuals {
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = pal.ground;
    v.window_fill = pal.ground;
    v.window_stroke = Stroke::new(1.0_f32, pal.rule);
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.extreme_bg_color = if dark { rgb(0x1B1B1A) } else { Color32::WHITE };
    v.faint_bg_color = pal.control;
    v.hyperlink_color = pal.lines[Line::Upload as usize];
    v.error_fg_color = pal.error;
    v.selection.bg_fill = pal.selection;
    v.selection.stroke = Stroke::new(1.0_f32, pal.ink);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.rule);
    v.widgets.noninteractive.fg_stroke.color = pal.ink;
    for (w, fill) in [(&mut v.widgets.inactive, pal.control), (&mut v.widgets.hovered, pal.rule), (&mut v.widgets.active, pal.rule), (&mut v.widgets.open, pal.control)] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.fg_stroke.color = pal.ink;
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.muted);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.ink);
    v
}

/// Action families; each owns one colour and one section of the grid. Display only: tiles stay in `Grid::actions`.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Files,
    Upload,
    Images,
    Apps,
    System,
}

const LINES: [(Line, &str, &str); 5] = [
    (Line::Files, "Files line", "파일 노선"),
    (Line::Upload, "Upload line", "업로드 노선"),
    (Line::Images, "Images line", "이미지 노선"),
    (Line::Apps, "Apps line", "앱 노선"),
    (Line::System, "System line", "시스템 노선"),
];

fn line_of(k: &Kind) -> Line {
    match k {
        Kind::MoveFiles { .. } | Kind::CopyFiles { .. } | Kind::MoveToTrash | Kind::SaveText { .. } | Kind::RenameFiles { .. } | Kind::CopyPath { .. } | Kind::MergePdfs { .. } | Kind::FixKoreanNames | Kind::ZipForWindows { .. } => Line::Files,
        Kind::Imgur { .. } | Kind::AmazonS3 { .. } | Kind::SftpUpload { .. } | Kind::ShortenUrl { .. } | Kind::ShortIo { .. } | Kind::ImgBB { .. } => Line::Upload,
        Kind::ResizeImages { .. } | Kind::ConvertImages { .. } | Kind::RemoveImageMetadata { .. } | Kind::Tinify { .. } => Line::Images,
        Kind::OpenApplication { .. } | Kind::OpenFile { .. } | Kind::OpenUrl { .. } | Kind::RunShortcut { .. } | Kind::CreateNote { .. } | Kind::Script { .. } | Kind::RunAppleScript { .. } | Kind::InstallApplication { .. } => Line::Apps,
        Kind::AirDrop | Kind::Folder { .. } | Kind::App { .. } => Line::System,
    }
}

/// The grid's sections in display order: "Folders and apps", then each non-empty line, with the real tile indexes.
fn sections(g: &Grid) -> Vec<(Section, Option<Line>, Vec<usize>)> {
    let mut out = vec![];
    if !g.folders.is_empty() {
        out.push((Section::Folders, None, (0..g.folders.len()).collect()));
    }
    for (line, ..) in LINES {
        let idx: Vec<usize> = (0..g.actions.len()).filter(|&i| line_of(&g.actions[i].kind) == line).collect();
        if !idx.is_empty() {
            out.push((Section::Actions, Some(line), idx));
        }
    }
    out
}

/// Two-letter bullet code ("Cp", "S3"); scripts, folders and apps use their name.
fn bullet_code(t: &Tile) -> String {
    let fixed = match t.kind {
        Kind::MoveFiles { .. } => "Mv",
        Kind::CopyFiles { .. } => "Cp",
        Kind::OpenApplication { .. } => "Op",
        Kind::OpenFile { .. } => "Of",
        Kind::OpenUrl { .. } => "Ur",
        Kind::MoveToTrash => "Tr",
        Kind::SaveText { .. } => "Tx",
        Kind::RenameFiles { .. } => "Rn",
        Kind::ResizeImages { .. } => "Rz",
        Kind::ConvertImages { .. } => "Cv",
        Kind::RemoveImageMetadata { .. } => "Md",
        Kind::RunShortcut { .. } => "Sc",
        Kind::CreateNote { .. } => "Nt",
        Kind::Imgur { .. } => "Im",
        Kind::AmazonS3 { .. } => "S3",
        Kind::SftpUpload { .. } => "Sf",
        Kind::ShortenUrl { .. } => "Tu",
        Kind::ShortIo { .. } => "Si",
        Kind::AirDrop => "Ad",
        Kind::CopyPath { .. } => "Pa",
        Kind::RunAppleScript { .. } => "As",
        Kind::InstallApplication { .. } => "In",
        Kind::ImgBB { .. } => "Ib",
        Kind::Tinify { .. } => "Tf",
        Kind::MergePdfs { .. } => "Pd",
        Kind::FixKoreanNames => "Kr",
        Kind::ZipForWindows { .. } => "Zw",
        Kind::Script { .. } | Kind::Folder { .. } | Kind::App { .. } => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    let mut c = t.name.chars().filter(|c| c.is_alphanumeric());
    let first = c.next().map_or("?".into(), |c| c.to_uppercase().to_string());
    first + &c.next().map(|c| c.to_lowercase().to_string()).unwrap_or_default()
}

/// Flat line bullet: filled circle with a white code, or a muted 2 px ring when the action isn't set up.
fn draw_bullet(p: &egui::Painter, r: Rect, fill: Option<Color32>, muted: Color32, code: &str) {
    let rad = r.width() / 2.0;
    let fs = r.width() * 18.0 / 52.0;
    match fill {
        Some(c) => {
            p.circle_filled(r.center(), rad, c);
            p.text(r.center(), Align2::CENTER_CENTER, code, FontId::new(fs, bold()), Color32::WHITE);
        }
        None => {
            p.circle_stroke(r.center(), rad - 1.0, Stroke::new(2.0_f32, muted));
            p.text(r.center(), Align2::CENTER_CENTER, code, FontId::new(fs, bold()), muted);
        }
    }
}

fn dashed_circle(p: &egui::Painter, c: Pos2, rad: f32, stroke: Stroke) {
    let pts: Vec<Pos2> = (0..=72).map(|i| c + Vec2::angled(i as f32 / 72.0 * std::f32::consts::TAU) * rad).collect();
    p.add(egui::Shape::dashed_line(&pts, stroke, 4.0, 3.0));
}

/// Add to Yard: dashed muted circle with a plus.
fn draw_add(p: &egui::Painter, r: Rect, muted: Color32) {
    let (c, s) = (r.center(), r.width());
    dashed_circle(p, c, s / 2.0 - 1.0, Stroke::new(2.0_f32, muted));
    let a = s * 0.17;
    p.line_segment([c - Vec2::new(a, 0.0), c + Vec2::new(a, 0.0)], Stroke::new(2.0_f32, muted));
    p.line_segment([c - Vec2::new(0.0, a), c + Vec2::new(0.0, a)], Stroke::new(2.0_f32, muted));
}

/// Fallback when the system icon isn't available: flat folder.
fn draw_folder(p: &egui::Painter, r: Rect, color: Color32) {
    let s = r.width();
    let body = Rect::from_center_size(r.center() + Vec2::new(0.0, s * 0.06), Vec2::new(s * 0.94, s * 0.72));
    let tab = Rect::from_min_size(body.min - Vec2::new(0.0, s * 0.12), Vec2::new(s * 0.4, s * 0.2));
    p.rect_filled(tab, CornerRadius::same((s * 0.07) as u8), color);
    p.rect_filled(body, CornerRadius::same((s * 0.09) as u8), color);
}

/// Fallback when the system icon isn't available: plain app square.
fn draw_app(p: &egui::Painter, r: Rect, pal: &Pal) {
    let sq = r.shrink(r.width() * 0.04);
    let cr = CornerRadius::same((sq.width() * 0.23) as u8);
    p.rect_filled(sq, cr, pal.app_bg);
    p.rect_stroke(sq, cr, Stroke::new(1.0_f32, pal.rule), StrokeKind::Inside);
}

/// The Finder icon of a file, folder or app, rendered to `px` square pixels.
#[cfg(target_os = "macos")]
fn system_icon(path: &Path, px: usize) -> Option<egui::ColorImage> {
    use objc2::ClassType;
    use objc2_app_kit::{NSBitmapImageRep, NSGraphicsContext, NSWorkspace};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    if !path.exists() {
        return None;
    }
    // SAFETY: main-thread AppKit calls; the bitmap owns its buffer of px*px*4 bytes (8-bit RGBA, rows packed).
    unsafe {
        let img = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&path.to_string_lossy()));
        let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), px as isize, px as isize, 8, 4, true, false, &NSString::from_str("NSDeviceRGBColorSpace"), (px * 4) as isize, 32)?;
        let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
        let prev = NSGraphicsContext::currentContext();
        NSGraphicsContext::setCurrentContext(Some(&ctx));
        img.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(px as f64, px as f64)));
        ctx.flushGraphics();
        NSGraphicsContext::setCurrentContext(prev.as_deref());
        let data = rep.bitmapData();
        (!data.is_null()).then(|| egui::ColorImage::from_rgba_premultiplied([px, px], std::slice::from_raw_parts(data, px * px * 4)))
    }
}

#[cfg(not(target_os = "macos"))]
fn system_icon(_: &Path, _: usize) -> Option<egui::ColorImage> {
    None
}

/// Font family for the one bold weight (Helvetica Neue Medium when the system has it).
fn bold() -> egui::FontFamily {
    egui::FontFamily::Name("bold".into())
}

/// SF (system font) for text and one bold weight, egui's fonts as fallbacks for symbols, then
/// Apple SD Gothic Neo (Regular 0, SemiBold 4) for 한글, which none of those have.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families[&egui::FontFamily::Proportional].clone();
    // Read once and kept for the app's life, so two faces of one collection share the bytes.
    let read = |path: &str| std::fs::read(path).ok().map(|b| &*Box::leak(b.into_boxed_slice()));
    let mut add = |key: &str, bytes: Option<&'static [u8]>, index: u32| {
        fonts.font_data.insert(key.into(), Arc::new(egui::FontData { index, ..egui::FontData::from_static(bytes?) }));
        Some(key.to_string())
    };
    let gothic = read("/System/Library/Fonts/AppleSDGothicNeo.ttc");
    let regular = add("sf", read("/System/Library/Fonts/SFNS.ttf"), 0);
    let medium = add("sf-bold", read("/System/Library/Fonts/HelveticaNeue.ttc"), 10);
    let (ko_regular, ko_medium) = (add("ko", gothic, 0), add("ko-bold", gothic, 4));
    let family = |latin: Option<String>, korean: Option<String>| latin.into_iter().chain(fallback.iter().cloned()).chain(korean).collect::<Vec<_>>();
    fonts.families.insert(egui::FontFamily::Proportional, family(regular.clone(), ko_regular.clone()));
    fonts.families.insert(bold(), family(medium.or(regular), ko_medium.or(ko_regular)));
    ctx.set_fonts(fonts);
}

/// Small button with a drawn cross: SF maps U+2715 to a blank glyph, so "✕" showed as an empty box.
fn close_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let r = ui.add(egui::Button::new("").small().min_size(Vec2::splat(16.0)));
    let (c, a, s) = (r.rect.center(), Vec2::splat(3.5), Stroke::new(1.5_f32, ui.style().interact(&r).fg_stroke.color));
    ui.painter().line_segment([c - a, c + a], s);
    ui.painter().line_segment([c + Vec2::new(a.x, -a.y), c - Vec2::new(a.x, -a.y)], s);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    r.on_hover_text(label)
}

/// Flat coloured dot that marks a Siding item's kind (folder, file, text) in place of emoji.
fn dot(ui: &mut egui::Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, c);
}

fn folder_row(ui: &mut egui::Ui, path: &mut PathBuf) {
    ui.horizontal(|ui| {
        ui.label(if path.as_os_str().is_empty() { tr("No folder selected", "선택한 폴더 없음").into() } else { short_label(&path.display().to_string(), 34) });
        if ui.button(tr("Choose Folder…", "폴더 선택…")).clicked() {
            if let Some(p) = rfd::FileDialog::new().set_title(tr("Select a destination folder", "대상 폴더를 선택하세요")).pick_folder() {
                *path = p;
            }
        }
    });
}

/// Quality shows only for JPG and WEBP; range 0–100 (validation in 0x10000ca1a).
fn quality_row(ui: &mut egui::Ui, format: Option<ImgFormat>, quality: &mut u8) {
    if format.is_some_and(ImgFormat::has_quality) {
        ui.label(tr("Quality:", "품질:"));
        ui.add(egui::Slider::new(quality, 0..=100));
        ui.end_row();
    }
}

fn output_row(ui: &mut egui::Ui, out: &mut Output, ask: bool) {
    ui.label(tr("Save to:", "저장 위치:"));
    ui.vertical(|ui| {
        if ui.radio(*out == Output::SourceFolder, tr("Same folder as the original", "원본과 같은 폴더")).clicked() {
            *out = Output::SourceFolder;
        }
        if ask && ui.radio(*out == Output::Ask, tr("Ask for a folder each time", "매번 폴더 묻기")).clicked() {
            *out = Output::Ask;
        }
        if ui.radio(matches!(out, Output::Folder(_)), tr("A folder", "지정한 폴더")).clicked() && !matches!(out, Output::Folder(_)) {
            *out = Output::Folder(PathBuf::new());
        }
        if let Output::Folder(p) = out {
            folder_row(ui, p);
        }
        if ui.radio(*out == Output::DropBar, tr("Siding", "대기선")).clicked() {
            *out = Output::DropBar;
        }
    });
}

/// Password-style field; the value goes to the Keychain on Save, so an empty field keeps the saved one.
fn secret_row(ui: &mut egui::Ui, label: &str, _id: &str, secret: &mut String) {
    ui.label(label);
    ui.add(egui::TextEdit::singleline(secret).password(true).hint_text(tr("kept in Keychain; empty = unchanged", "키체인에 보관 · 비워 두면 그대로")));
}

fn output_ready(out: &Output) -> bool {
    !matches!(out, Output::Folder(p) if p.as_os_str().is_empty())
}

fn short_label(s: &str, max: usize) -> String {
    if s.chars().count() > max { format!("{}…", s.chars().take(max - 1).collect::<String>()) } else { s.to_string() }
}

/// Design D's tile column is 104 pt at the default icon size, so the whole grid is the original's gridWidth × this.
const DESIGN_SCALE: f32 = 104.0 / (DEFAULT_ICON_SIZE + COL_GAP);
/// Space above the first row, and a section's label block (22 above, 30 label, 18 below).
const FIRST_ROW_TOP: f32 = 16.0;
const SECTION_HEAD: f32 = 22.0 + 30.0 + 18.0;

/// Bullet diameter: 52 pt at the default icon size, scaled with the icon-size setting.
fn bullet_size(icon: f32) -> f32 {
    (icon * 52.0 / DEFAULT_ICON_SIZE).round()
}

/// One grid cell: icon, then the name in at most two lines. `hot` (the drop target under the pointer) rings the icon;
/// `round` makes that ring a circle; `dim` prints the name muted (Add to Yard, actions that aren't set up).
#[allow(clippy::too_many_arguments)]
fn cell(ui: &mut egui::Ui, size: f32, label: &str, hot: bool, round: bool, dim: bool, pal: &Pal, draw: impl FnOnce(&egui::Painter, Rect)) -> egui::Response {
    let w = ((size + COL_GAP) * DESIGN_SCALE).round();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, size + ROW_EXTRA), Sense::click());
    let p = ui.painter_at(rect);
    let d = bullet_size(size);
    let icon = Rect::from_center_size(Pos2::new(rect.center().x, rect.min.y + 6.0 + d / 2.0), Vec2::splat(d));
    draw(&p, icon);
    // 150 ms ring in: a 3 pt gap in the ground colour, then a 2 pt ink ring.
    let t = ui.ctx().animate_bool_with_time(resp.id.with("hot"), hot, 0.15);
    if t > 0.0 {
        let ring = icon.expand(4.0);
        let cr = if round { ring.width() / 2.0 } else { 14.0 };
        p.rect_stroke(ring, CornerRadius::same(cr as u8), Stroke::new(2.0_f32, pal.ink.gamma_multiply(t)), StrokeKind::Middle);
    }
    let color = if dim { pal.muted } else if resp.hovered() { pal.ink } else { pal.name };
    let mut job = egui::text::LayoutJob::simple(label.to_owned(), FontId::proportional(12.0), color, w - 12.0);
    job.wrap.max_rows = 2;
    job.halign = egui::Align::Center;
    p.galley(Pos2::new(rect.center().x, icon.max.y + 8.0), p.layout_job(job), color);
    resp.on_hover_text(label)
}

/// What a tile shows: the system icon for folders and apps, a line bullet for actions.
fn draw_tile(p: &egui::Painter, r: Rect, t: &Tile, tex: Option<egui::TextureId>, off: bool, pal: &Pal) {
    match (&t.kind, tex) {
        (Kind::Folder { .. } | Kind::App { .. }, Some(tex)) => {
            p.image(tex, r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        (Kind::Folder { .. }, None) => draw_folder(p, r, pal.folder),
        (Kind::App { .. }, None) => draw_app(p, r, pal),
        (k, _) => draw_bullet(p, r, (!off).then(|| pal.lines[line_of(k) as usize]), pal.muted, &bullet_code(t)),
    }
}

/// Section label: optional line-colour dot, bold label, item count on the right, 1 pt rule underneath.
fn section_header(ui: &mut egui::Ui, pal: &Pal, dot: Option<Color32>, label: &str, n: usize) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    let r = r.shrink2(Vec2::new(22.0, 0.0));
    let p = ui.painter();
    let mut x = r.min.x;
    if let Some(c) = dot {
        p.circle_filled(Pos2::new(x + 6.0, r.center().y), 6.0, c);
        x += 22.0;
    }
    p.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, label, FontId::new(13.0, bold()), pal.ink);
    p.text(Pos2::new(r.max.x, r.center().y), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(13.0), pal.ink.gamma_multiply(0.45));
    p.hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0_f32, pal.rule));
}

/// Widgets on a sign band: white text, no frames until hovered.
fn band_style(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(Color32::WHITE);
    v.weak_text_color = Some(Color32::from_white_alpha(160));
    v.hyperlink_color = Color32::WHITE;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.weak_bg_fill = Color32::TRANSPARENT;
        w.bg_fill = Color32::TRANSPARENT;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke.color = Color32::WHITE;
    }
    v.widgets.hovered.weak_bg_fill = Color32::from_white_alpha(30);
    v.widgets.active.weak_bg_fill = Color32::from_white_alpha(45);
    v.widgets.open.weak_bg_fill = Color32::from_white_alpha(30);
}

/// Settings control on the top band: a drawn gear.
fn gear_button(ui: &mut egui::Ui) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr("Settings", "설정")));
    let col = Color32::WHITE.gamma_multiply(if resp.hovered() { 1.0 } else { 0.8 });
    let (p, c) = (ui.painter(), r.center());
    p.circle_stroke(c, 4.5, Stroke::new(2.0_f32, col));
    for i in 0..8 {
        let d = Vec2::angled(i as f32 * std::f32::consts::TAU / 8.0);
        p.line_segment([c + d * 6.0, c + d * 9.0], Stroke::new(2.5_f32, col));
    }
    resp
}

/// "Siding" with its item count in a pill; one toggle.
fn dropbar_button(ui: &mut egui::Ui, pal: &Pal, n: usize, open: bool) -> egui::Response {
    let p = ui.painter().clone();
    let text = p.layout_no_wrap(tr("Siding", "대기선").into(), FontId::proportional(14.0), Color32::WHITE);
    let count = p.layout_no_wrap(n.to_string(), FontId::new(12.0, bold()), pal.pill.1);
    let pill_w = (count.size().x + 12.0).max(22.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(text.size().x + 7.0 + pill_w + 12.0, 28.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, open, tr(format!("Siding, {n} items"), format!("대기선, 항목 {n}개"))));
    if open || resp.hovered() {
        p.rect_filled(r, CornerRadius::same(6), Color32::from_white_alpha(if open { 38 } else { 24 }));
    }
    p.galley(Pos2::new(r.min.x + 6.0, r.center().y - text.size().y / 2.0), text, Color32::WHITE);
    let pill = Rect::from_min_size(Pos2::new(r.max.x - 6.0 - pill_w, r.center().y - 11.0), Vec2::new(pill_w, 22.0));
    p.rect_filled(pill, CornerRadius::same(11), pal.pill.0);
    p.galley(pill.center() - count.size() / 2.0, count, pal.pill.1);
    resp
}

/// Thin 4 pt progress line for the status band.
fn progress_line(ui: &mut egui::Ui, f: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(140.0, 4.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(2), Color32::from_white_alpha(50));
    ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * f.clamp(0.0, 1.0), 4.0)), CornerRadius::same(2), Color32::WHITE);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let pal = pal(self.store.dark);
        ctx.set_visuals(visuals(pal, self.store.dark));

        // Screenshot mode: draw ~120 frames, then save the window picture and quit.
        if let Some(path) = self.shot.clone() {
            self.frame += 1;
            ctx.request_repaint();
            if self.frame == SCREENSHOT_FRAMES {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let img = ctx.input(|i| i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
            if let Some(img) = img {
                let [w, h] = img.size;
                let _ = image::save_buffer(&path, img.as_raw(), w as u32, h as u32, image::ColorType::Rgba8);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        // Items held in Siding that were moved away are dropped from it.
        let gi = self.store.selected.min(self.store.grids.len() - 1);
        self.store.grids[gi].dropbar.retain(|it| !matches!(it, Item::File(p) if !p.exists()));
        // Items dragged out to another app leave the bar unless it's locked (removeDraggedStackItem 0x10007c07c).
        let out = std::mem::take(&mut *self.dragged_out.lock().unwrap());
        if !out.is_empty() && !self.store.grids[gi].dropbar_locked {
            self.store.grids[gi].dropbar.retain(|it| !matches!(it, Item::File(p) if out.contains(p)));
            self.write_store();
        }

        let (hovering, dropped, pointer, alt) = ctx.input(|i| {
            (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>(), i.pointer.latest_pos(), i.modifiers.alt)
        });
        let hot = if hovering { pointer.and_then(|p| self.rects.iter().find(|(r, _)| r.contains(p)).map(|(_, t)| *t)) } else { None };

        let mut clicked: Option<Target> = None;
        let mut remove: Option<(Section, usize)> = None;
        let mut edit: Option<(Section, usize)> = None;
        let mut rects = vec![];

        // ---- top bar: yard switcher, Siding toggle, settings ----
        let band = egui::Frame::new().fill(pal.sign).inner_margin(egui::Margin::symmetric(16, 10));
        let top = egui::TopBottomPanel::top("top").show_separator_line(false).frame(band).show(ctx, |ui| {
            band_style(ui);
            ui.horizontal(|ui| {
                let names: Vec<String> = self.store.grids.iter().map(|g| g.name.clone()).collect();
                let mut sel = self.store.selected;
                egui::ComboBox::from_id_salt("grid").selected_text(egui::RichText::new(&names[sel.min(names.len() - 1)]).font(FontId::new(16.0, bold()))).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut sel, i, n);
                    }
                });
                if sel != self.store.selected {
                    self.store.selected = sel;
                    self.pending.clear();
                    self.write_store();
                }
                if ui.button("+").on_hover_text(tr("New yard", "새 야드")).clicked() {
                    let n = self.store.grids.len() + 1;
                    let mut g = default_grid(&tr(format!("Yard {n}"), format!("야드 {n}")));
                    g.folders.clear();
                    g.actions.clear();
                    self.store.grids.push(g);
                    self.store.selected = self.store.grids.len() - 1;
                    self.write_store();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if gear_button(ui).on_hover_text(tr("Settings", "설정")).clicked() {
                        self.settings_open = !self.settings_open;
                    }
                    let n = self.grid().dropbar.len();
                    if dropbar_button(ui, pal, n, self.dropbar_open).clicked() {
                        self.dropbar_open = !self.dropbar_open;
                    }
                });
            });
        });
        // The band's 1 pt bottom edge (same colour as the band in light mode).
        ctx.layer_painter(egui::LayerId::background()).hline(top.response.rect.x_range(), top.response.rect.max.y - 0.5, Stroke::new(1.0_f32, pal.edge));

        // ---- bottom: task progress / notices / pending items ----
        let task = {
            let mut t = self.task.lock().unwrap();
            if let Some(c) = t.clipboard.take() {
                ctx.copy_text(c);
            }
            let made = std::mem::take(&mut t.to_dropbar);
            if !made.is_empty() {
                self.store.grids[gi].dropbar.extend(made.into_iter().map(Item::File));
                self.dropbar_open = true;
                self.write_store();
            }
            (t.label.clone(), t.progress, t.running, t.finished.clone(), t.error.clone())
        };
        let status = egui::TopBottomPanel::bottom("status").show_separator_line(false).min_height(STATUS_BAR_HEIGHT).frame(band.inner_margin(egui::Margin::symmetric(16, 16))).show(ctx, |ui| {
            band_style(ui);
            ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_white_alpha(24);
            if !self.pending.is_empty() {
                ui.horizontal(|ui| {
                    let n = self.pending.len();
                    let ready = tr(format!("{n} item{} ready — click a tile to use {}", if n == 1 { "" } else { "s" }, if n == 1 { "it" } else { "them" }), format!("항목 {n}개 준비됨 — 사용할 타일을 클릭하세요"));
                    ui.label(egui::RichText::new(ready).font(FontId::new(14.0, bold())));
                    if ui.button(tr("Put on Siding", "대기선에 두기")).clicked() {
                        clicked = Some(Target::DropBar);
                    }
                    if ui.button(tr("Cancel", "취소")).clicked() {
                        self.pending.clear();
                    }
                });
            } else if task.2 {
                ui.horizontal(|ui| {
                    ui.label(&task.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        match task.1 {
                            Some(p) => {
                                ui.add_sized([44.0, 20.0], egui::Label::new(egui::RichText::new(format!("{:.0}%", p * 100.0)).color(Color32::from_white_alpha(180))));
                                progress_line(ui, p);
                            }
                            None => {
                                ui.spinner();
                            }
                        }
                    });
                });
            } else if let Some(e) = &task.4 {
                ui.horizontal(|ui| {
                    ui.colored_label(pal.band_error, format!("{} — {e}", tr("Failed", "실패했어요")));
                    if ui.small_button(tr("Dismiss", "닫기")).clicked() {
                        *self.task.lock().unwrap() = Task::default();
                    }
                });
            } else if let Some((msg, dir)) = &task.3 {
                ui.horizontal(|ui| {
                    let r = if dir.is_some() { ui.link(msg) } else { ui.label(msg) };
                    if r.clicked() {
                        if let Some(d) = dir {
                            open_path(&d.to_string_lossy());
                        }
                    }
                    if ui.small_button(tr("Dismiss", "닫기")).clicked() {
                        *self.task.lock().unwrap() = Task::default();
                    }
                });
            } else if let Some(n) = self.notice.clone() {
                ui.horizontal(|ui| {
                    ui.label(n);
                    if ui.small_button(tr("Dismiss", "닫기")).clicked() {
                        self.notice = None;
                    }
                });
            } else {
                ui.weak(tr("Drop files on a tile, or click one to open it.", "타일에 파일을 놓거나, 클릭해서 여세요.")).on_hover_text(tr("Hold Option while dropping to copy instead of move.", "놓을 때 Option 키를 누르고 있으면 옮기지 않고 복사해요."));
            }
        });
        ctx.layer_painter(egui::LayerId::background()).hline(status.response.rect.x_range(), status.response.rect.min.y + 0.5, Stroke::new(1.0_f32, pal.edge));

        // ---- Siding shelf ----
        if self.dropbar_open {
            egui::SidePanel::right("dropbar").resizable(true).default_width(220.0).show(ctx, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.heading(tr("Siding", "대기선"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if close_button(ui, tr("Close Siding", "대기선 닫기")).clicked() {
                            self.dropbar_open = false;
                        }
                    });
                });
                let r = ui.max_rect();
                rects.push((r, Target::DropBar));
                ui.separator();
                let items = self.grid().dropbar.clone();
                if items.is_empty() {
                    ui.weak(tr("The Siding is empty.", "대기선이 비어 있어요."));
                    ui.add_space(4.0);
                    ui.weak(tr("Drop files here to hold them for later, then use them on any tile.", "여기에 파일을 놓아 두었다가 아무 타일에서나 쓰세요."));
                }
                let mut remove_item = None;
                egui::ScrollArea::vertical().max_height(ui.available_height() - 90.0_f32).show(ui, |ui| {
                    for (i, it) in items.iter().enumerate() {
                        ui.horizontal(|ui| {
                            match it {
                                Item::File(p) => {
                                    dot(ui, if p.is_dir() { pal.folder } else { pal.lines[Line::Files as usize] });
                                    let r = ui.add(egui::Button::new(short_label(&display_name(p), 22)).sense(Sense::click_and_drag())).on_hover_text(tr("Click to use on a tile, or drag it to another app", "클릭해서 타일에 쓰거나, 다른 앱으로 드래그하세요"));
                                    if r.clicked() {
                                        self.pending = vec![p.clone()];
                                        self.pending_from_bar = true;
                                    }
                                    // Dragging out to another app (DropbarController drag source; the item leaves an unlocked bar).
                                    if r.drag_started() && self.shot.is_none() {
                                        let (out, path) = (self.dragged_out.clone(), p.clone());
                                        let c = ctx.clone();
                                        let done = move |res: drag::DragResult, _| {
                                            if matches!(res, drag::DragResult::Dropped) {
                                                out.lock().unwrap().push(path.clone());
                                                c.request_repaint();
                                            }
                                        };
                                        if let Err(e) = drag::start_drag(frame, drag::DragItem::Files(vec![p.clone()]), drag::Image::Raw(glyph_png(64)), done, Default::default()) {
                                            self.notice = Some(tr(format!("Couldn't start dragging: {e}"), format!("드래그를 시작하지 못했어요: {e}")));
                                        }
                                    }
                                }
                                Item::Text(t) => {
                                    dot(ui, pal.lines[Line::System as usize]);
                                    if ui.button(format!("“{}”", short_label(t.lines().next().unwrap_or(""), 22))).on_hover_text(tr("Copy to clipboard", "클립보드에 복사")).clicked() {
                                        ctx.copy_text(t.clone());
                                        self.notice = Some(tr("Siding Item Copied to Clipboard", "대기선 항목을 클립보드에 복사했어요").into());
                                    }
                                }
                            }
                            if close_button(ui, tr("Remove", "제거")).clicked() {
                                remove_item = Some(i);
                            }
                        });
                    }
                });
                if let Some(i) = remove_item {
                    self.grid().dropbar.remove(i);
                    self.write_store();
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.dropbar_text).hint_text(tr("Add text…", "텍스트 추가…")).desired_width(130.0));
                    if ui.button(tr("Add", "추가")).clicked() && !self.dropbar_text.trim().is_empty() {
                        let t = std::mem::take(&mut self.dropbar_text);
                        self.grid().dropbar.push(Item::Text(t));
                        self.write_store();
                    }
                    // DropbarController addTextToDropbarFromClipboard (0x100076758): only text is read.
                    if ui.button(tr("Paste", "붙여넣기")).on_hover_text(tr("Add Text from Clipboard", "클립보드의 텍스트 추가")).clicked() {
                        let t = read_clipboard();
                        if t.is_empty() {
                            self.notice = Some(tr("Clipboard has no text.", "클립보드에 텍스트가 없어요.").into());
                        } else {
                            self.grid().dropbar.push(Item::Text(t));
                            self.write_store();
                        }
                    }
                });
                if ui.add_enabled(!items.is_empty(), egui::Button::new(tr("Copy All to Clipboard", "모두 클립보드에 복사"))).clicked() {
                    let (text, files, msg) = dropbar_clip(&items);
                    if files.is_empty() {
                        ctx.copy_text(text);
                        self.notice = Some(msg);
                    } else if copy_files_to_clipboard(&files) {
                        self.notice = Some(msg);
                    } else {
                        self.notice = Some(tr("Couldn't put the files on the clipboard.", "파일을 클립보드에 넣지 못했어요.").into());
                    }
                }
                ui.horizontal(|ui| {
                    let files: Vec<PathBuf> = items.iter().filter_map(|it| if let Item::File(p) = it { Some(p.clone()) } else { None }).collect();
                    if ui.add_enabled(!files.is_empty(), egui::Button::new(tr("Use All", "모두 사용"))).clicked() {
                        self.pending = files;
                        self.pending_from_bar = true;
                    }
                    // GridActionMenu lockDropbarItems / unlockDropbarItems (0x10001fde1 / 0x100020078).
                    let locked = self.grid().dropbar_locked;
                    if ui.button(if locked { tr("Unlock Items", "잠금 해제") } else { tr("Lock Items", "항목 잠그기") }).on_hover_text(tr("Locked items stay on the Siding after you use them.", "잠근 항목은 사용한 뒤에도 대기선에 남아요.")).clicked() {
                        self.grid().dropbar_locked = !locked;
                        self.write_store();
                    }
                    if ui.add_enabled(!items.is_empty(), egui::Button::new(tr("Clear Siding", "대기선 비우기"))).clicked() {
                        self.grid().dropbar.clear();
                        self.write_store();
                    }
                });
            });
        }

        // ---- the yard ----
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal.ground)).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let size = self.grid().icon_size;
                let cols = self.columns();
                let (folders, actions) = (self.grid().folders.clone(), self.grid().actions.clone());
                let off: Vec<bool> = actions.iter().map(|t| self.missing_key(&t.kind)).collect();
                let tex: [Vec<Option<egui::TextureId>>; 2] = [&folders, &actions].map(|v| v.iter().map(|t| self.icon(ctx, &t.kind)).collect());
                // Special row (Siding + Add to Yard) first, then "Folders and apps" and each non-empty line (addSpecialActions / addGridActions).
                let mut rows_of: Vec<(Option<(Option<Line>, usize)>, Vec<Target>)> = vec![(None, vec![Target::DropBar, Target::Add(Section::Folders)])];
                for (section, line, idx) in sections(self.grid()) {
                    rows_of.push((Some((line, idx.len())), idx.into_iter().map(|i| Target::Tile(section, i)).collect()));
                }
                ui.add_space(FIRST_ROW_TOP);
                for (head, cells) in rows_of {
                    if let Some((line, n)) = head {
                        ui.add_space(22.0);
                        let label = line.map_or(tr("Folders and apps", "폴더와 앱"), |l| tr(LINES[l as usize].1, LINES[l as usize].2));
                        section_header(ui, pal, line.map(|l| pal.lines[l as usize]), label, n);
                        ui.add_space(18.0);
                    }
                    for row in cells.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.add_space((GRID_MARGIN / 2.0 * DESIGN_SCALE).round());
                            for &t in row {
                                let is_hot = hot == Some(t);
                                let resp = match t {
                                    Target::DropBar => cell(ui, size, tr("Siding", "대기선"), is_hot, true, false, pal, |p, r| draw_bullet(p, r, Some(pal.lines[Line::System as usize]), pal.muted, "Sd")),
                                    Target::Add(_) => cell(ui, size, tr("Add to Yard", "야드에 추가"), is_hot, true, true, pal, |p, r| draw_add(p, r, pal.muted)),
                                    Target::Tile(s, i) => {
                                        let (tile, off) = if s == Section::Folders { (&folders[i], false) } else { (&actions[i], off[i]) };
                                        let label = if off { format!("{} · {}", tile.name, tr("no key", "키 없음")) } else { tile.name.clone() };
                                        let round = !matches!(tile.kind, Kind::Folder { .. } | Kind::App { .. });
                                        let tex = tex[s as usize][i];
                                        let r = cell(ui, size, &label, is_hot, round, off, pal, |p, r| draw_tile(p, r, tile, tex, off, pal));
                                        r.context_menu(|ui| {
                                            ui.label(egui::RichText::new(tile.kind.title()).weak());
                                            if ui.button(tr("Edit…", "편집…")).clicked() {
                                                edit = Some((s, i));
                                                ui.close();
                                            }
                                            if ui.button(tr("Remove", "제거")).clicked() {
                                                remove = Some((s, i));
                                                ui.close();
                                            }
                                        });
                                        r
                                    }
                                };
                                if resp.clicked() {
                                    match t {
                                        Target::Add(s) => self.add_menu = Some((s, resp.rect.left_bottom())),
                                        _ => clicked = Some(t),
                                    }
                                }
                                rects.push((resp.rect, t));
                            }
                        });
                    }
                }
            });
        });
        self.rects = rects;

        // The window follows the grid's size, as the original resizes its grid window (setGridSize:withAnimation:).
        // Leave room for the menu bar and the Dock.
        let want = self.window_size(ctx.input(|i| i.viewport().monitor_size).map_or(900.0, |m| m.y - 120.0));
        if self.sized_to != Some(want) {
            self.sized_to = Some(want);
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
        }

        // ---- handle clicks and drops ----
        if let Some(t) = clicked {
            let files = std::mem::take(&mut self.pending);
            // Items taken out of an unlocked Siding and used on a tile leave it (removeDraggedStackItem 0x10007c07c).
            if std::mem::take(&mut self.pending_from_bar) && matches!(t, Target::Tile(..)) && !self.grid().dropbar_locked {
                self.grid().dropbar.retain(|it| !matches!(it, Item::File(p) if files.contains(p)));
                self.write_store();
            }
            self.activate(ctx, t, files, alt);
        }
        if !dropped.is_empty() {
            match pointer.and_then(|p| self.rects.iter().find(|(r, _)| r.contains(p)).map(|(_, t)| *t)) {
                Some(t) => self.activate(ctx, t, dropped, alt),
                // shortcut: some systems don't report the pointer during a file drag, so drops outside a tile wait for a click.
                None => {
                    self.pending = dropped;
                    self.pending_from_bar = false;
                }
            }
        }
        if let Some((s, i)) = remove {
            self.tiles(s).remove(i);
            self.write_store();
        }
        if let Some((s, i)) = edit {
            let tile = self.tiles(s)[i].clone();
            self.editing = Some(Editing { section: s, index: Some(i), tile, secret: String::new() });
        }

        // ---- Add to Yard menu ----
        if let Some((section, pos)) = self.add_menu {
            let mut close = false;
            let area = egui::Area::new(egui::Id::new("add_menu")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(180.0);
                    if ui.button(tr("Add Folder…", "폴더 추가…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title(tr("Choose a folder to add", "추가할 폴더를 고르세요")).pick_folder() {
                            self.tiles(Section::Folders).push(Tile { name: display_name(&p), kind: Kind::Folder { path: p } });
                            self.write_store();
                        }
                        close = true;
                    }
                    if ui.button(tr("Add Application…", "응용 프로그램 추가…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title(tr("Choose an Application", "응용 프로그램을 고르세요")).pick_file() {
                            self.tiles(Section::Folders).push(Tile { name: display_name(&p), kind: Kind::App { path: p } });
                            self.write_store();
                        }
                        close = true;
                    }
                    ui.separator();
                    ui.weak(tr("Add Action", "액션 추가"));
                    for k in Kind::catalog() {
                        if ui.button(k.title()).on_hover_text(k.description()).clicked() {
                            let s = if section == Section::Folders { Section::Actions } else { section };
                            self.editing = Some(Editing { section: s, index: None, tile: Tile { name: k.title().into(), kind: k }, secret: String::new() });
                            close = true;
                        }
                    }
                });
            });
            if close || (area.response.clicked_elsewhere() && self.frame_since_menu(ctx)) {
                self.add_menu = None;
            }
        }

        // ---- edit / configure a tile ----
        if let Some(mut ed) = self.editing.take() {
            let mut open = true;
            let mut done = false;
            let mut cancel = false;
            let title = if ed.index.is_some() { tr(format!("Edit {}", ed.tile.name), format!("{} 편집", ed.tile.name)) } else { ed.tile.kind.title().to_string() };
            egui::Window::new(title).id(egui::Id::new("edit")).open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                let desc = ed.tile.kind.description();
                if !desc.is_empty() {
                    ui.weak(desc);
                    ui.add_space(4.0);
                }
                egui::Grid::new("edit_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Name:", "이름:"));
                    ui.text_edit_singleline(&mut ed.tile.name);
                    ui.end_row();
                    let name = &mut ed.tile.name;
                    match &mut ed.tile.kind {
                        Kind::Folder { path } | Kind::MoveFiles { dest: path } | Kind::CopyFiles { dest: path } | Kind::SaveText { dest: path } => {
                            ui.label(tr("Folder:", "폴더:"));
                            folder_row(ui, path);
                        }
                        Kind::RenameFiles { dest, move_files, open_after } => {
                            ui.label(tr("Folder:", "폴더:"));
                            folder_row(ui, dest);
                            ui.end_row();
                            ui.label("");
                            ui.vertical(|ui| {
                                ui.checkbox(move_files, tr("Move files (off: copy them)", "파일 옮기기 (끄면 복사)"));
                                ui.checkbox(open_after, tr("Open files after renaming", "이름을 바꾼 뒤 파일 열기"));
                            });
                        }
                        Kind::ResizeImages { width, height, format, quality, out } => {
                            // 0 = not set; at least one side must be 1–10000 (0x10000ca1a).
                            ui.label(tr("Width:", "너비:"));
                            ui.add(egui::DragValue::new(width).range(0..=10000).suffix(" px"));
                            ui.end_row();
                            ui.label(tr("Height:", "높이:"));
                            ui.add(egui::DragValue::new(height).range(0..=10000).suffix(" px"));
                            ui.end_row();
                            ui.label(tr("Format:", "포맷:"));
                            egui::ComboBox::from_id_salt("resize_fmt").selected_text(format.map_or(tr("Same as original", "원본과 같게"), ImgFormat::label)).show_ui(ui, |ui| {
                                ui.selectable_value(format, None, tr("Same as original", "원본과 같게"));
                                for f in ImgFormat::ALL {
                                    ui.selectable_value(format, Some(f), f.label());
                                }
                            });
                            ui.end_row();
                            quality_row(ui, *format, quality);
                            output_row(ui, out, false);
                        }
                        Kind::ConvertImages { format, quality, out } => {
                            ui.label(tr("Format:", "포맷:"));
                            egui::ComboBox::from_id_salt("convert_fmt").selected_text(format.label()).show_ui(ui, |ui| {
                                for f in ImgFormat::ALL {
                                    ui.selectable_value(format, f, f.label());
                                }
                            });
                            ui.end_row();
                            quality_row(ui, Some(*format), quality);
                            output_row(ui, out, false);
                        }
                        Kind::RemoveImageMetadata { gps_only, keep_icc } => {
                            ui.label(tr("Remove:", "제거할 항목:"));
                            ui.vertical(|ui| {
                                ui.radio_value(gps_only, false, tr("All metadata", "모든 메타데이터"));
                                ui.radio_value(gps_only, true, tr("GPS location only", "GPS 위치만"));
                                ui.add_enabled(!*gps_only, egui::Checkbox::new(keep_icc, tr("Keep the colour profile", "색상 프로파일 유지")));
                            });
                        }
                        Kind::RunShortcut { name: sc } => {
                            ui.label(tr("Shortcut:", "단축어:"));
                            ui.horizontal(|ui| {
                                let list = self.shortcuts.get_or_insert_with(list_shortcuts);
                                egui::ComboBox::from_id_salt("shortcut").selected_text(if sc.is_empty() { tr("Choose…", "선택…") } else { sc.as_str() }).show_ui(ui, |ui| {
                                    for s in list.iter() {
                                        if ui.selectable_label(sc == s, s).clicked() {
                                            *sc = s.clone();
                                            *name = s.clone();
                                        }
                                    }
                                });
                                ui.add(egui::TextEdit::singleline(sc).hint_text(tr("or type its name", "또는 이름 입력")).desired_width(120.0));
                            });
                        }
                        Kind::CreateNote { folder } => {
                            ui.label(tr("Notes folder:", "메모 폴더:"));
                            ui.horizontal(|ui| {
                                let list = self.note_folders.get_or_insert_with(list_note_folders);
                                egui::ComboBox::from_id_salt("notes_folder").selected_text(if folder.is_empty() { tr("Choose…", "선택…") } else { folder.as_str() }).show_ui(ui, |ui| {
                                    for s in list.iter() {
                                        ui.selectable_value(folder, s.clone(), s);
                                    }
                                });
                                ui.add(egui::TextEdit::singleline(folder).desired_width(110.0));
                            });
                        }
                        Kind::App { path } | Kind::OpenApplication { app: path } | Kind::OpenFile { file: path } => {
                            ui.label(tr("Item:", "항목:"));
                            ui.horizontal(|ui| {
                                ui.label(if path.as_os_str().is_empty() { tr("Nothing selected", "선택한 항목 없음").into() } else { short_label(&path.display().to_string(), 34) });
                                if ui.button(tr("Choose…", "선택…")).clicked() {
                                    if let Some(p) = rfd::FileDialog::new().pick_file() {
                                        // UseSelectedItemNameAndIcon: the tile takes the chosen item's name.
                                        *name = display_name(&p);
                                        *path = p;
                                    }
                                }
                            });
                        }
                        Kind::OpenUrl { url } => {
                            ui.label(tr("Address:", "주소:"));
                            ui.text_edit_singleline(url);
                        }
                        Kind::Imgur { client_id } => {
                            ui.label("Client ID:");
                            ui.add(egui::TextEdit::singleline(client_id).hint_text(tr("from api.imgur.com", "api.imgur.com에서 발급")));
                        }
                        Kind::AmazonS3 { server, bucket, access_key, folder, root_url, secret_id } => {
                            for (label, v, hint) in [(tr("Server:", "서버:"), server, ""), (tr("Bucket:", "버킷:"), bucket, ""), ("Access Key ID:", access_key, ""), (tr("Folder:", "폴더:"), folder, tr("optional", "선택 사항")), (tr("Root URL:", "루트 URL:"), root_url, tr("optional, for the link", "선택 사항, 링크용"))] {
                                ui.label(label);
                                ui.add(egui::TextEdit::singleline(v).hint_text(hint));
                                ui.end_row();
                            }
                            secret_row(ui, "Secret Access Key:", secret_id, &mut ed.secret);
                        }
                        Kind::SftpUpload { host, port, user, remote_path, root_url, key_file, secret_id } => {
                            for (label, v, hint) in [(tr("Server:", "서버:"), host, ""), (tr("Username:", "사용자 이름:"), user, ""), (tr("Remote path:", "원격 경로:"), remote_path, "/var/www/files"), (tr("Root URL:", "루트 URL:"), root_url, tr("optional, for the link", "선택 사항, 링크용"))] {
                                ui.label(label);
                                ui.add(egui::TextEdit::singleline(v).hint_text(hint));
                                ui.end_row();
                            }
                            ui.label(tr("Port:", "포트:"));
                            ui.add(egui::DragValue::new(port).range(1..=65535));
                            ui.end_row();
                            ui.label(tr("Key file:", "키 파일:"));
                            ui.horizontal(|ui| {
                                ui.label(if key_file.as_os_str().is_empty() { tr("None (password)", "없음 (암호 사용)").into() } else { short_label(&key_file.display().to_string(), 28) });
                                if ui.button(tr("Choose…", "선택…")).clicked() {
                                    if let Some(p) = rfd::FileDialog::new().set_title(tr("Select an SSH private key", "SSH 개인 키를 선택하세요")).set_directory(home().join(".ssh")).pick_file() {
                                        *key_file = p;
                                    }
                                }
                                if !key_file.as_os_str().is_empty() && close_button(ui, tr("Clear key file", "키 파일 지우기")).clicked() {
                                    *key_file = PathBuf::new();
                                }
                            });
                            ui.end_row();
                            secret_row(ui, tr("Password / Passphrase:", "암호:"), secret_id, &mut ed.secret);
                        }
                        Kind::ShortenUrl { secret_id } => secret_row(ui, tr("TinyURL API Token:", "TinyURL API 토큰:"), secret_id, &mut ed.secret),
                        Kind::ShortIo { domain, secret_id } => {
                            // Option strings "Your Short.io domain" / "Short.io API key (stored in Keychain)".
                            ui.label(tr("Domain:", "도메인:"));
                            ui.add(egui::TextEdit::singleline(domain).hint_text(tr("Your Short.io domain", "내 Short.io 도메인")));
                            ui.end_row();
                            secret_row(ui, tr("API key:", "API 키:"), secret_id, &mut ed.secret);
                            ui.end_row();
                            ui.label("");
                            ui.hyperlink("https://short.io");
                        }
                        Kind::Script { bundle } => {
                            ui.label(tr("Bundle:", "번들:"));
                            ui.label(short_label(&bundle.display().to_string(), 40));
                        }
                        Kind::CopyPath { quotes } => {
                            ui.label("");
                            ui.checkbox(quotes, tr("Enclose copied paths in quotes", "복사한 경로를 따옴표로 감싸기"));
                        }
                        Kind::RunAppleScript { source, drags } => {
                            ui.label(tr("Runs on:", "실행 시점:"));
                            ui.horizontal(|ui| {
                                // handlesSelected: (0x100026af7): an empty script gets the drag template; the untouched template is cleared for clicks.
                                if ui.radio(*drags, tr("Dropped files", "파일을 놓을 때")).clicked() && !*drags {
                                    *drags = true;
                                    if source.trim().is_empty() {
                                        *source = APPLESCRIPT_DRAG_TEMPLATE.into();
                                    }
                                }
                                if ui.radio(!*drags, tr("Click", "클릭할 때")).clicked() && *drags {
                                    *drags = false;
                                    let squash = |s: &str| s.split_whitespace().collect::<String>();
                                    if squash(source) == squash(APPLESCRIPT_DRAG_TEMPLATE) {
                                        source.clear();
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label(tr("Script:", "스크립트:"));
                            ui.add(egui::TextEdit::multiline(source).code_editor().desired_rows(6).hint_text("display dialog \"Hello\""));
                        }
                        Kind::InstallApplication { main_folder, trash_source } => {
                            ui.label("");
                            ui.vertical(|ui| {
                                ui.checkbox(main_folder, tr("Install to /Applications rather than ~/Applications", "~/Applications 대신 /Applications에 설치"));
                                ui.checkbox(trash_source, tr("Move the source file to the Trash after installing", "설치한 뒤 원본 파일을 휴지통으로 이동"));
                            });
                        }
                        Kind::ImgBB { secret_id, auto_delete, interval } => {
                            secret_row(ui, tr("API key:", "API 키:"), secret_id, &mut ed.secret);
                            ui.end_row();
                            ui.label(tr("Auto-delete:", "자동 삭제:"));
                            ui.vertical(|ui| {
                                ui.radio_value(auto_delete, 0, tr("Never delete uploads", "삭제하지 않음"));
                                ui.radio_value(auto_delete, 1, tr("Ask each time", "매번 묻기"));
                                // chooseAutoDeleteOption: (0x10004384c) resets the interval to 300 s when this is picked.
                                if ui.radio_value(auto_delete, 2, tr("Delete after a time", "일정 시간 후 삭제")).changed() {
                                    *interval = IMGBB_DEFAULT_INTERVAL;
                                }
                                if *auto_delete == 2 {
                                    egui::ComboBox::from_id_salt("imgbb_interval").selected_text(imgbb_interval_title(*interval)).show_ui(ui, |ui| {
                                        for (en, k, secs) in IMGBB_INTERVALS {
                                            ui.selectable_value(interval, secs, tr(en, k));
                                        }
                                    });
                                }
                            });
                        }
                        Kind::Tinify { secret_id, out } => {
                            secret_row(ui, tr("API key:", "API 키:"), secret_id, &mut ed.secret);
                            ui.end_row();
                            output_row(ui, out, true);
                        }
                        Kind::MergePdfs { out } => {
                            output_row(ui, out, true);
                            ui.end_row();
                            ui.label("");
                            // Option help string of the Merge PDFs options view.
                            ui.weak(tr("Where the merged PDF is written; same folder uses the first PDF in the merge order", "병합한 PDF를 저장할 곳이에요. 같은 폴더는 병합 순서상 첫 PDF의 폴더예요"));
                        }
                        Kind::ZipForWindows { cp949, out } => {
                            ui.label(tr("Name encoding:", "이름 인코딩:"));
                            ui.vertical(|ui| {
                                ui.radio_value(cp949, false, tr("UTF-8 (Windows 10 and later)", "UTF-8 (Windows 10 이상)"));
                                ui.radio_value(cp949, true, tr("CP949 (older Windows, ALZip)", "CP949 (예전 Windows, 알집)"));
                            });
                            ui.end_row();
                            output_row(ui, out, true);
                        }
                        Kind::MoveToTrash | Kind::AirDrop | Kind::FixKoreanNames => {}
                    }
                    ui.end_row();
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let ready = match &ed.tile.kind {
                        Kind::Folder { path } | Kind::MoveFiles { dest: path } | Kind::CopyFiles { dest: path } | Kind::SaveText { dest: path } => !path.as_os_str().is_empty(),
                        Kind::App { path } | Kind::OpenApplication { app: path } | Kind::OpenFile { file: path } => !path.as_os_str().is_empty(),
                        Kind::OpenUrl { url } => resolve_url(url).is_some(),
                        Kind::MoveToTrash | Kind::RemoveImageMetadata { .. } | Kind::FixKoreanNames => true,
                        Kind::RenameFiles { dest, .. } => !dest.as_os_str().is_empty(),
                        Kind::ResizeImages { width, height, out, .. } => (*width > 0 || *height > 0) && output_ready(out),
                        Kind::ConvertImages { out, .. } => output_ready(out),
                        Kind::RunShortcut { name } => !name.trim().is_empty(),
                        Kind::CreateNote { folder } => !folder.trim().is_empty(),
                        Kind::Imgur { client_id } => !client_id.trim().is_empty(),
                        Kind::AmazonS3 { server, bucket, access_key, .. } => [server, bucket, access_key].iter().all(|s| !s.trim().is_empty()),
                        Kind::SftpUpload { host, user, .. } => !host.trim().is_empty() && !user.trim().is_empty(),
                        Kind::ShortenUrl { .. } | Kind::AirDrop => true,
                        Kind::ShortIo { domain, .. } => !domain.trim().is_empty(),
                        Kind::Script { bundle } => bundle.exists(),
                        Kind::CopyPath { .. } | Kind::InstallApplication { .. } | Kind::ImgBB { .. } => true,
                        Kind::RunAppleScript { source, .. } => !source.trim().is_empty(),
                        Kind::Tinify { out, .. } | Kind::MergePdfs { out } | Kind::ZipForWindows { out, .. } => output_ready(out),
                    } && !ed.tile.name.trim().is_empty();
                    if ui.add_enabled(ready, egui::Button::new(tr("Save", "저장"))).clicked() {
                        done = true;
                    }
                    if ui.button(tr("Cancel", "취소")).clicked() {
                        cancel = true;
                    }
                    if !ready {
                        // TinifyViewController validateFields (0x10002b94c): option 2 needs a path.
                        let no_folder = matches!(&ed.tile.kind, Kind::Tinify { out, .. } | Kind::MergePdfs { out } | Kind::ConvertImages { out, .. } | Kind::ResizeImages { out, .. } | Kind::ZipForWindows { out, .. } if !output_ready(out));
                        // RunAppleScriptViewController validateFields (0x100026f06).
                        let no_script = matches!(&ed.tile.kind, Kind::RunAppleScript { source, .. } if source.trim().is_empty());
                        let images = matches!(&ed.tile.kind, Kind::Tinify { .. } | Kind::ConvertImages { .. } | Kind::ResizeImages { .. });
                        let no_domain = matches!(&ed.tile.kind, Kind::ShortIo { domain, .. } if domain.trim().is_empty());
                        ui.weak(if no_folder && images {
                            tr("You must select an output folder for converted images.", "변환한 이미지를 저장할 폴더를 선택하세요.")
                        } else if no_folder {
                            // Merge PDFs options view string, worded for any action.
                            tr("Select an output folder.", "저장할 폴더를 선택하세요.")
                        } else if no_domain {
                            // ShortIOViewController validation message.
                            tr("You must enter a domain for this action.", "이 액션에 쓸 도메인을 입력하세요.")
                        } else if no_script {
                            tr("You must provide AppleScript to run for this action.", "이 액션에서 실행할 AppleScript를 입력하세요.")
                        } else {
                            tr("Choose where it should go first.", "먼저 대상을 선택하세요.")
                        });
                    }
                });
            });
            let secret_id = match &ed.tile.kind {
                Kind::AmazonS3 { secret_id, .. } | Kind::SftpUpload { secret_id, .. } | Kind::ShortenUrl { secret_id } | Kind::ShortIo { secret_id, .. } | Kind::ImgBB { secret_id, .. } | Kind::Tinify { secret_id, .. } => Some(secret_id.clone()),
                _ => None,
            };
            if let (true, Some(id)) = (done && !ed.secret.is_empty(), secret_id) {
                if let Err(e) = secret_set(&id, &ed.secret) {
                    self.notice = Some(e);
                }
                self.keys.remove(&id);
            }
            if done {
                let (s, i, t) = (ed.section, ed.index, ed.tile.clone());
                match i {
                    Some(i) => self.tiles(s)[i] = t,
                    None => self.tiles(s).push(t),
                }
                self.write_store();
            } else if open && !cancel {
                self.editing = Some(ed);
            }
        }

        // ---- Save Text dialog ----
        if let Some((dest, mut name, mut text)) = self.save_text.take() {
            let mut open = true;
            let mut keep = true;
            egui::Window::new(tr("Save Text", "텍스트 저장")).open(&mut open).collapsible(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.label(tr("Enter name for new text file (minus extension):", "새 텍스트 파일 이름(확장자 제외):"));
                ui.text_edit_singleline(&mut name);
                ui.add(egui::TextEdit::multiline(&mut text).hint_text(tr("Text to save", "저장할 텍스트")).desired_rows(6));
                ui.horizontal(|ui| {
                    if ui.add_enabled(!name.trim().is_empty(), egui::Button::new(tr("Save", "저장"))).clicked() {
                        let path = unique_dest(&dest, &format!("{}.txt", name.trim()));
                        match std::fs::write(&path, &text) {
                            Ok(()) => {
                                open_path(&path.to_string_lossy());
                                self.notice = Some(tr("Text Saved", "텍스트를 저장했어요").into());
                            }
                            Err(e) => self.notice = Some(tr(format!("Couldn't save text: {e}"), format!("텍스트를 저장하지 못했어요: {e}"))),
                        }
                        keep = false;
                    }
                    if ui.button(tr("Cancel", "취소")).clicked() {
                        keep = false;
                    }
                });
            });
            if open && keep {
                self.save_text = Some((dest, name, text));
            }
        }

        // ---- Rename dialog (Rename & Move/Copy action.rb: one new name per file) ----
        if let Some((kind, files, mut names)) = self.rename.take() {
            let mut open = true;
            let mut keep = true;
            egui::Window::new(kind.title()).open(&mut open).collapsible(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.label(tr("Enter new names:", "새 이름을 입력하세요:"));
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    egui::Grid::new("rename_grid").num_columns(2).show(ui, |ui| {
                        for (f, n) in files.iter().zip(names.iter_mut()) {
                            ui.weak(short_label(&file_name(f), 24));
                            ui.text_edit_singleline(n);
                            ui.end_row();
                        }
                    });
                });
                let ok = names.iter().all(|n| !n.trim().is_empty() && !n.contains(['/', '\\', ':']));
                ui.horizontal(|ui| {
                    if ui.add_enabled(ok, egui::Button::new(tr("Rename", "이름 변경"))).clicked() {
                        if let Kind::RenameFiles { dest, move_files, open_after } = &kind {
                            let names = names.iter().map(|n| n.trim().to_string()).collect();
                            self.begin_transfer(ctx, files.clone(), dest.clone(), Some(names), *move_files, *open_after);
                        }
                        keep = false;
                    }
                    if ui.button(tr("Cancel", "취소")).clicked() {
                        keep = false;
                    }
                    if !ok {
                        ui.weak(tr("Names can't be empty or contain / \\ :", "이름은 비워 둘 수 없고 / \\ : 를 쓸 수 없어요"));
                    }
                });
            });
            if open && keep {
                self.rename = Some((kind, files, names));
            }
        }

        // ---- Replace question (fc copier's ReplaceDialogView) ----
        if let Some(c) = self.conflict.as_mut() {
            let (src, dst) = c.jobs[c.at].clone();
            let more = c.jobs[c.at..].iter().filter(|(_, t)| t.exists()).count() > 1;
            let mut choice = None;
            egui::Window::new(tr("Replace?", "대치할까요?")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.set_max_width(340.0);
                let (what, verb) = match (ko(), dst.is_dir(), c.move_files) {
                    (false, d, m) => (if d { "folder" } else { "file" }, if m { "moving" } else { "copying" }),
                    (true, d, m) => (if d { "폴더" } else { "파일" }, if m { "옮기는" } else { "복사하는" }),
                };
                ui.label(egui::RichText::new(tr(format!("A {what} named “{}” already exists in this location.", file_name(&dst)), format!("이 위치에 이름이 “{}”인 {what}이(가) 이미 있어요.", file_name(&dst)))).strong());
                ui.label(tr(format!("Do you want to replace it with the one you're {verb}?"), format!("지금 {verb} 항목으로 대치할까요?")));
                ui.weak(short_label(&src.display().to_string(), 50));
                if more {
                    ui.checkbox(&mut c.apply_all, tr("Apply to all", "모두에 적용"));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Stop", "중단")).clicked() {
                        choice = Some(0);
                    }
                    if ui.button(tr("Skip", "건너뛰기")).clicked() {
                        choice = Some(1);
                    }
                    if ui.button(tr("Replace", "대치")).clicked() {
                        choice = Some(2);
                    }
                });
            });
            match choice {
                Some(0) => self.conflict = None,
                Some(1) if c.apply_all => {
                    let at = c.at;
                    let mut i = 0;
                    c.jobs.retain(|(_, t)| {
                        i += 1;
                        i <= at || !t.exists()
                    });
                }
                Some(1) => {
                    c.jobs.remove(c.at);
                }
                Some(_) => c.at = if c.apply_all { c.jobs.len() } else { c.at + 1 },
                None => {}
            }
            if choice.is_some() {
                self.resolve_conflicts(ctx);
            }
        }

        // ---- Shorten URL confirmation (shortener.rb, clicked) ----
        if let Some((url, sid)) = self.shorten.take() {
            let mut answer = None;
            egui::Window::new(Kind::ShortenUrl { secret_id: String::new() }.title()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.set_max_width(340.0);
                ui.label(tr(format!("Shorten '{}' using TinyURL?", short_label(&url, 80)), format!("‘{}’을(를) TinyURL로 줄일까요?", short_label(&url, 80))));
                ui.horizontal(|ui| {
                    if ui.button(tr("OK", "확인")).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(tr("Cancel", "취소")).clicked() {
                        answer = Some(false);
                    }
                });
            });
            match answer {
                Some(true) => self.shorten_now(ctx, url, sid),
                Some(false) => {}
                None => self.shorten = Some((url, sid)),
            }
        }

        // ---- Short.io confirmation (action.py clicked: "Confirm Shorten URL") ----
        if let Some((url, domain, key)) = self.shortio_ask.take() {
            let mut answer = None;
            egui::Window::new(tr("Confirm Shorten URL", "URL 줄이기 확인")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.set_max_width(340.0);
                ui.label(tr(format!("Shorten '{}' using Short.io?", short_label(&url, 80)), format!("‘{}’을(를) Short.io로 줄일까요?", short_label(&url, 80))));
                ui.horizontal(|ui| {
                    if ui.button(tr("OK", "확인")).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(tr("Cancel", "취소")).clicked() {
                        answer = Some(false);
                    }
                });
            });
            match answer {
                Some(true) => self.shortio_now(ctx, url, domain, key),
                Some(false) => self.notice = Some(tr("Cancelled", "취소했어요").into()),
                None => self.shortio_ask = Some((url, domain, key)),
            }
        }

        // ---- ImgBB "ask each time" (auto_delete_option 1) ----
        if let Some((key, files, interval)) = self.imgbb_ask.take() {
            let mut answer = None;
            egui::Window::new("ImgBB").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.label(tr(
                    format!("Delete the uploaded image{} automatically {}?", if files.len() == 1 { "" } else { "s" }, imgbb_interval_title(interval).to_lowercase()),
                    format!("올린 이미지를 {}에 자동으로 삭제할까요?", imgbb_interval_title(interval)),
                ));
                ui.horizontal(|ui| {
                    if ui.button(tr("Keep", "유지")).clicked() {
                        answer = Some(None);
                    }
                    if ui.button(tr("Delete Later", "나중에 삭제")).clicked() {
                        answer = Some(Some(interval));
                    }
                    if ui.button(tr("Cancel", "취소")).clicked() {
                        answer = Some(Some(0));
                    }
                });
            });
            match answer {
                Some(Some(0)) => {}
                Some(exp) => self.imgbb_upload(ctx, key, files, exp),
                None => self.imgbb_ask = Some((key, files, interval)),
            }
        }

        // ---- Merge PDFs ordering window (PDFMergeWindowController; the preview pane isn't rebuilt) ----
        if let Some((mut rows, mut sel, out)) = self.merge.take() {
            let mut open = true;
            let mut answer = None;
            let max_w = ctx.screen_rect().width() - 40.0;
            egui::Window::new(tr("Arrange your PDFs", "PDF 순서 정하기")).open(&mut open).collapsible(false).resizable(false).max_width(max_w).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.label(tr("Drag PDFs to set the ordering and then click Merge PDFs to complete the merge.", "PDF를 드래그해 순서를 정한 뒤 PDF 병합을 클릭하세요."));
                ui.weak(tr("Merged from top to bottom", "위에서 아래 순서로 합쳐요"));
                ui.add_space(4.0);
                let mut moved = None;
                for (i, (path, problem)) in rows.iter().enumerate() {
                    let r = ui.dnd_drag_source(egui::Id::new(("merge_row", i)), i, |ui| {
                        // Problem text goes on its own line so long names and messages don't widen the window past the grid.
                        ui.vertical(|ui| {
                            let c = ui.selectable_label(sel == Some(i), format!("{}. {}", i + 1, file_name(path))).clicked();
                            if let Some(p) = problem {
                                ui.indent(("merge_problem", i), |ui| ui.colored_label(ui.visuals().error_fg_color, *p));
                            }
                            c
                        })
                        .inner
                    });
                    if r.inner {
                        sel = Some(i);
                    }
                    if let Some(from) = r.response.dnd_release_payload::<usize>() {
                        moved = Some((*from, i));
                    }
                }
                let n = rows.len();
                ui.horizontal(|ui| {
                    let arrow = |ui: &mut egui::Ui, on: bool, glyph: &str, label: &'static str| {
                        let r = ui.add_enabled(on, egui::Button::new(glyph)).on_hover_text(label);
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, on, label));
                        r.clicked()
                    };
                    let (up, down) = (sel.filter(|&i| i > 0), sel.filter(|&i| i + 1 < n));
                    if arrow(ui, up.is_some(), tr("Up", "위로"), tr("Move selected PDF up", "선택한 PDF를 위로")) {
                        moved = up.map(|i| (i, i - 1));
                    }
                    if arrow(ui, down.is_some(), tr("Down", "아래로"), tr("Move selected PDF down", "선택한 PDF를 아래로")) {
                        moved = down.map(|i| (i, i + 1));
                    }
                });
                if let Some((from, to)) = moved {
                    let row = rows.remove(from);
                    rows.insert(to, row);
                    sel = Some(to);
                }
                ui.weak(tr("Your original PDFs will be kept.", "원본 PDF는 그대로 남아요."));
                let blocked = rows.iter().any(|r| r.1.is_some());
                if blocked {
                    ui.colored_label(ui.visuals().error_fg_color, tr("Unlock or replace the marked PDFs and try again.", "표시된 PDF의 잠금을 풀거나 바꾼 뒤 다시 시도하세요."));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Cancel", "취소")).clicked() {
                        answer = Some(false);
                    }
                    if ui.add_enabled(!blocked, egui::Button::new(tr("Merge PDFs", "PDF 병합"))).clicked() {
                        answer = Some(true);
                    }
                });
            });
            match answer {
                Some(true) => self.merge_now(ctx, rows.into_iter().map(|r| r.0).collect(), out),
                // Cancel stops the run quietly (action.py: order_pdfs returned None).
                Some(false) => {}
                None if open => self.merge = Some((rows, sel, out)),
                None => {}
            }
        }

        // ---- Create Note dialog ----
        if let Some((folder, mut text)) = self.note.take() {
            let mut open = true;
            let mut keep = true;
            egui::Window::new(tr("Create Note", "메모 만들기")).open(&mut open).collapsible(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.weak(tr(format!("New note in the \"{folder}\" folder of Notes"), format!("메모 앱의 ‘{folder}’ 폴더에 새 메모를 만들어요")));
                ui.add(egui::TextEdit::multiline(&mut text).hint_text(tr("Note text", "메모 내용")).desired_rows(6));
                ui.horizontal(|ui| {
                    if ui.add_enabled(!text.trim().is_empty(), egui::Button::new(tr("Create Note", "메모 만들기"))).clicked() {
                        self.notice = Some(match create_note(&folder, &text) {
                            Ok(()) => tr("Note created", "메모를 만들었어요").into(),
                            Err(e) => tr(format!("Couldn't create note: {e}"), format!("메모를 만들지 못했어요: {e}")),
                        });
                        keep = false;
                    }
                    if ui.button(tr("Cancel", "취소")).clicked() {
                        keep = false;
                    }
                });
            });
            if open && keep {
                self.note = Some((folder, text));
            }
        }

        // ---- settings ----
        if self.settings_open {
            let mut open = true;
            let mut changed = false;
            let mut new_hotkey = None;
            if self.recording {
                let press = ctx.input(|i| i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } => Some((physical_key.unwrap_or(*key), *modifiers)),
                    _ => None,
                }));
                match press {
                    Some((egui::Key::Escape, _)) => self.recording = false,
                    Some((egui::Key::Backspace | egui::Key::Delete, _)) => {
                        self.recording = false;
                        new_hotkey = Some(String::new());
                    }
                    Some((k, m)) => {
                        if let Some(s) = hotkey_from_keys(k, m) {
                            self.recording = false;
                            new_hotkey = Some(s);
                        }
                    }
                    None => {}
                }
            }
            egui::Window::new(tr("Settings", "설정")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                let g = &mut self.store.grids[gi];
                ui.horizontal(|ui| {
                    ui.label(tr("Yard name:", "야드 이름:"));
                    changed |= ui.text_edit_singleline(&mut g.name).changed();
                });
                let cols = columns_for(g.cols, 2, &[g.folders.len(), g.actions.len()]);
                let min_icon = icon_size_for_width(MIN_GRID_WIDTH, cols).min(MAX_ICON_SIZE);
                changed |= ui.add(egui::Slider::new(&mut g.icon_size, min_icon..=MAX_ICON_SIZE).text(tr("Icon size", "아이콘 크기"))).changed();
                let mut auto = g.cols.is_none();
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut auto, tr("Automatic columns", "열 개수 자동")).changed();
                    if !auto {
                        let mut c = g.cols.unwrap_or(4);
                        changed |= ui.add(egui::DragValue::new(&mut c).range(1..=12)).changed();
                        g.cols = Some(c);
                    }
                });
                if auto {
                    g.cols = None;
                }
                changed |= ui.checkbox(&mut self.store.dark, tr("Always use dark mode", "항상 다크 모드 사용")).changed();
                changed |= ui.checkbox(&mut self.store.play_sounds, tr("Play sounds", "사운드 재생")).changed();
                ui.horizontal(|ui| {
                    ui.label(tr("Shortcut:", "단축키:"));
                    if self.recording {
                        ui.weak(tr("Press keys…", "키를 누르세요…"));
                    } else {
                        ui.label(hotkey_symbols(&self.store.hotkey));
                    }
                    if ui.button(tr("Record", "녹화")).clicked() {
                        self.recording = true;
                    }
                    if ui.button(tr("Reset", "기본값")).clicked() {
                        self.recording = false;
                        new_hotkey = Some(default_hotkey());
                    }
                });
                ui.separator();
                if ui.add_enabled(self.store.grids.len() > 1, egui::Button::new(tr("Delete this yard", "이 야드 삭제"))).clicked() {
                    self.store.grids.remove(gi);
                    self.store.selected = 0;
                    changed = true;
                }
            });
            if let Some(s) = new_hotkey {
                if self.register_hotkey(&s) {
                    self.store.hotkey = s;
                    changed = true;
                }
            }
            if changed {
                self.write_store();
            }
            self.recording &= open;
            self.settings_open = open;
        }
    }
}

impl App {
    /// Registers `s` (empty: none) in place of the current global shortcut. If the system refuses it,
    /// the old one stays and the status band says why.
    fn register_hotkey(&mut self, s: &str) -> bool {
        let new = s.parse::<global_hotkey::hotkey::HotKey>().ok();
        let Some((m, cur)) = &mut self.hk else { return true };
        if *cur == new {
            return true;
        }
        if let Some(n) = new {
            if m.register(n).is_err() {
                self.notice = Some(tr("This shortcut is in use by another app", "다른 앱이 쓰고 있는 단축키예요").into());
                return false;
            }
        }
        if let Some(c) = cur.take() {
            let _ = m.unregister(c);
        }
        *cur = new;
        true
    }

    /// The Add menu opens on a click; ignore that same click when deciding to close it.
    fn frame_since_menu(&self, ctx: &egui::Context) -> bool {
        !ctx.input(|i| i.pointer.primary_clicked() && self.rects.iter().any(|(r, t)| matches!(t, Target::Add(_)) && i.pointer.interact_pos().is_some_and(|p| r.contains(p))))
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let mut viewport = egui::ViewportBuilder::default().with_title("Spurline").with_inner_size([620.0, 480.0]).with_min_inner_size([MIN_GRID_WIDTH, 300.0]).with_drag_and_drop(true);
    // An empty icon keeps eframe from putting egui's logo over the app bundle's icon in the Dock.
    viewport = viewport.with_icon(egui::IconData::default());
    if shot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if shot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(
        "Spurline",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            let hk = if shot.is_none() { menu_bar_and_hotkey(&cc.egui_ctx) } else { None };
            let mut app = App::new(shot);
            if hk.is_some() {
                app.hk = hk.map(|m| (m, None));
                let s = app.store.hotkey.clone();
                app.register_hotkey(&s);
            }
            Ok(Box::new(app))
        }),
    )
}

/// Menu bar icon (click shows/hides the yard, menu: Open Spurline / Quit) and the global shortcut
/// manager; the caller registers the saved shortcut with it.
fn menu_bar_and_hotkey(ctx: &egui::Context) -> Option<global_hotkey::GlobalHotKeyManager> {
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use tray_icon::{menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem}, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let open = MenuItem::new(tr("Open Spurline", "Spurline 열기"), true, None);
    let quit = MenuItem::new(tr("Quit Spurline", "Spurline 종료"), true, None);
    let menu = Menu::new();
    let _ = menu.append_items(&[&open, &PredefinedMenuItem::separator(), &quit]);
    let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
    if let Ok(icon) = tray_icon::Icon::from_rgba(glyph_rgba(44), 44, 44) {
        match TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_icon(icon).with_icon_as_template(true).with_tooltip("Spurline").build() {
            Ok(t) => {
                Box::leak(Box::new(t)); // lives as long as the app
            }
            Err(e) => eprintln!("menu bar icon: {e}"),
        }
    }
    let c = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            toggle_grid(&c, false);
        }
    }));
    let c = ctx.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        if e.id == open_id {
            toggle_grid(&c, true);
        } else if e.id == quit_id {
            toggle_grid(&c, true);
            c.send_viewport_cmd(egui::ViewportCommand::Close);
            c.request_repaint();
        }
    }));
    // Only one shortcut is ever registered, so any press toggles the yard.
    let m = GlobalHotKeyManager::new().ok()?;
    let c = ctx.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            toggle_grid(&c, false);
        }
    }));
    Some(m)
}

/// Shows the grid in front, or hides it when it's already in front (unless `show_only`).
#[cfg(target_os = "macos")]
fn toggle_grid(ctx: &egui::Context, show_only: bool) {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    #[allow(deprecated, unused_unsafe)]
    unsafe {
        if app.isActive() && !show_only {
            app.hide(None);
        } else {
            app.unhide(None);
            app.activateIgnoringOtherApps(true);
        }
    }
    ctx.request_repaint();
}

#[cfg(not(target_os = "macos"))]
fn toggle_grid(ctx: &egui::Context, show_only: bool) {
    let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(focused && !show_only));
    if !focused || show_only {
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_default_and_symbols() {
        // A settings file from before the shortcut existed gets ⌃⌥D.
        let old: Store = serde_json::from_str(r#"{"grids":[],"selected":0,"dark":false,"play_sounds":true}"#).unwrap();
        assert_eq!(old.hotkey, DEFAULT_HOTKEY);
        assert_eq!(hotkey_symbols(&old.hotkey), "⌃⌥D");
        let mut s = default_store();
        s.hotkey = hotkey_from_keys(egui::Key::Num5, egui::Modifiers { mac_cmd: true, shift: true, ..Default::default() }).unwrap();
        let back: Store = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(hotkey_symbols(&back.hotkey), "⇧⌘5");
        assert_eq!(hotkey_from_keys(egui::Key::F3, egui::Modifiers::NONE).as_deref(), Some("F3"));
        assert_eq!(hotkey_from_keys(egui::Key::D, egui::Modifiers::SHIFT), None);
        assert_eq!(hotkey_symbols(""), "None");
    }

    #[test]
    fn dropbar_clip_rules() {
        let one = dropbar_clip(&[Item::Text("a".into())]);
        assert_eq!((one.0.as_str(), one.1.len()), ("a", 0));
        assert!(one.2.starts_with("Siding Item Copied") && one.2.ends_with("Text now on clipboard"));
        let mixed = dropbar_clip(&[Item::Text("a".into()), Item::Text("b".into()), Item::File(PathBuf::from("/tmp/x"))]);
        assert_eq!((mixed.0.as_str(), mixed.1.len()), ("a\nb", 1));
        assert!(mixed.2.starts_with("Siding Stack Copied") && mixed.2.ends_with("Files now on clipboard"));
    }

    #[test]
    fn url_rules() {
        assert_eq!(resolve_url("  "), None);
        assert_eq!(resolve_url("example.com").unwrap(), "https://example.com");
        assert_eq!(resolve_url("http://a.com").unwrap(), "http://a.com");
        assert_eq!(resolve_url("mailto:x@y.z").unwrap(), "mailto:x@y.z");
        assert_eq!(resolve_url("localhost:8080").unwrap(), "https://localhost:8080");
        assert_eq!(resolve_url("my.host:3000/x").unwrap(), "https://my.host:3000/x");
        assert_eq!(resolve_url("/Users/a").unwrap(), "/Users/a");
        assert_eq!(resolve_url("FILE:///tmp/a").unwrap(), "/tmp/a");
    }

    #[test]
    fn grid_rules() {
        assert_eq!([0, 3, 4, 5, 10, 11, 18, 19, 28, 29, 40, 41, 45, 46, 50, 99].map(grid_columns), [3, 3, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 10]);
        assert_eq!(columns_for(None, 2, &[0, 0]), 3);
        assert_eq!(columns_for(None, 2, &[12, 2]), 6);
        assert_eq!(columns_for(Some(4), 2, &[30]), 4);
        assert_eq!(grid_width(70.0, 3), 300.0);
        assert_eq!(icon_size_for_width(370.0, 3), 93.0);
    }

    #[test]
    fn line_sections() {
        let mut g = default_grid("t");
        g.actions.insert(1, Tile { name: "my tool".into(), kind: Kind::Script { bundle: PathBuf::new() } });
        let s: Vec<(Option<Line>, Vec<usize>)> = sections(&g).into_iter().map(|(_, l, i)| (l, i)).collect();
        // Copy, Trash and Save Text keep their real indexes 0, 2, 3; only non-empty lines show.
        assert!(s == vec![(None, vec![0, 1]), (Some(Line::Files), vec![0, 2, 3]), (Some(Line::Apps), vec![1])]);
        assert_eq!(g.actions.iter().map(bullet_code).collect::<Vec<_>>(), ["Cp", "My", "Tr", "Tx"]);
    }

    #[test]
    fn image_rules() {
        assert_eq!(resize_dims(2000, 1000, 1000, 0), (1000, 500));
        assert_eq!(resize_dims(2000, 1000, 0, 250), (500, 250));
        assert_eq!(resize_dims(2000, 1000, 500, 500), (500, 250));
        assert_eq!((full_quality(0), full_quality(80)), (100, 80));
        let dir = std::env::temp_dir().join(format!("dropgrid-img-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbImage::new(8, 4).save(dir.join("a.png")).unwrap();
        write_image(&dir.join("a.png"), &dir.join("a.jpg"), Some((4, 0)), ImgFormat::Jpg, 90, true).unwrap();
        assert_eq!(image::image_dimensions(dir.join("a.jpg")).unwrap(), (4, 2));
        write_image(&dir.join("a.jpg"), &dir.join("a.webp"), None, ImgFormat::Webp, 90, false).unwrap();
        // Little-endian TIFF: IFD0 at 8 with one entry (GPS, 0x8825 → 26); GPS block with one RATIONAL[3] at 44.
        let mut t = vec![0u8; 70];
        t[..8].copy_from_slice(&[b'I', b'I', 42, 0, 8, 0, 0, 0]);
        t[8..22].copy_from_slice(&[1, 0, 0x25, 0x88, 4, 0, 1, 0, 0, 0, 26, 0, 0, 0]);
        t[26..40].copy_from_slice(&[1, 0, 2, 0, 5, 0, 3, 0, 0, 0, 44, 0, 0, 0]);
        t[44..68].fill(7);
        assert_eq!(clear_gps_tiff(&mut t), Some(true));
        assert!(t[26..68].iter().all(|b| *b == 0) && t[8] == 1);
        assert_eq!(clear_gps_tiff(&mut [0u8; 4]), None);
        assert!(image::open(dir.join("a.webp")).is_ok() && !dir.join("a.webp.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upload_rules() {
        assert_eq!(s3_region("s3.amazonaws.com"), "us-east-1");
        assert_eq!(s3_region("https://s3.eu-west-2.amazonaws.com/"), "eu-west-2");
        assert_eq!(s3_region("s3-ap-southeast-1.amazonaws.com"), "ap-southeast-1");
        assert_eq!(s3_region("minio.local:9000"), "us-east-1");
        assert_eq!(url_encode("a b/ü.txt", true), "a%20b/%C3%BC.txt");
        assert_eq!(join_url("https://x.com/f/", "a b.png"), "https://x.com/f/a%20b.png");
        assert_eq!(normalize_short_url(" example.com/x ").unwrap(), "http://example.com/x");
        assert_eq!(normalize_short_url("not a url"), None);
        assert!(is_tinyurl("https://tinyurl.com/abc"));
        let d = finish_upload(vec!["u1".into(), "u2".into()], "https://x");
        assert_eq!((d.msg.as_str(), d.clipboard.as_deref()), ("URLs are now on clipboard", Some("u1\nu2")));
        assert_eq!(finish_upload(vec!["u".into()], "").msg, "Upload Complete");
        let tmp = std::env::temp_dir();
        assert!(sftp_zip_allowed(&[tmp.clone()]) && sftp_zip_allowed(&[PathBuf::from("/no/a"), PathBuf::from("/no/b")]));
        assert!(!sftp_zip_allowed(&[tmp.clone(), tmp.clone()]) && !sftp_zip_allowed(&[tmp, PathBuf::from("/no/a")]));
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        let ps = [PathBuf::from("/a b"), PathBuf::from("/c")];
        assert_eq!(copy_paths(&ps, false), "/a b\n/c");
        assert_eq!(copy_paths(&ps, true), "\"/a b\"\n\"/c\"");
        assert_eq!(run_applescript("on run argv\nreturn (count of argv) as text\nend run", &ps).unwrap(), "2");
        assert!(run_applescript("this is not applescript", &[]).unwrap_err().starts_with("AppleScript Error"));
        // The original's drag template runs, and draggedFiles holds POSIX files (quotes in names are escaped).
        assert!(run_applescript(APPLESCRIPT_DRAG_TEMPLATE, &ps).unwrap().starts_with("file "));
        let odd = [PathBuf::from("/tmp/a \"q\".txt")];
        assert_eq!(run_applescript("POSIX path of (item 1 of draggedFiles)", &odd).unwrap(), "/tmp/a \"q\".txt");
        assert_eq!(install_app(Path::new("/x/readme.txt"), &std::env::temp_dir(), false, &std::env::temp_dir(), &|_, _| {}).err().unwrap(), "Drop an application, a .dmg or a .zip");
        assert_eq!(upload_imgbb("k", &[PathBuf::from("a.pdf")], None, &|_, _| {}).err().unwrap(), "Only image files are supported");
        assert_eq!(upload_imgur("id", &[PathBuf::from("a.pdf")], false, Path::new("/tmp")).err().unwrap(), "Only image files are supported");
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Install Application for real: a plain .app, a .zip made with ditto and a .dmg made with hdiutil.
    #[test]
    fn install_application_for_real() {
        let d = scratch("install");
        let app = d.join("Fake.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), "<plist/>").unwrap();
        let none = |_: String, _: f32| {};
        let r = install_app(&app, &d.join("dest1"), false, &d.join("tmp"), &none).unwrap();
        assert_eq!(r.msg, "Fake Successfully Installed");
        assert!(d.join("dest1/Fake.app/Contents/Info.plist").exists() && app.exists());
        let zip = d.join("Fake.zip");
        assert!(Command::new("ditto").args(["-c", "-k", "--keepParent"]).arg(&app).arg(&zip).status().unwrap().success());
        install_app(&zip, &d.join("dest2"), false, &d.join("tmp"), &none).unwrap();
        assert!(d.join("dest2/Fake.app/Contents/Info.plist").exists());
        // Installing again replaces the old copy.
        install_app(&zip, &d.join("dest2"), false, &d.join("tmp"), &none).unwrap();
        assert_eq!(std::fs::read_dir(d.join("dest2")).unwrap().count(), 1);
        let dmg = d.join("Fake.dmg");
        let made = Command::new("hdiutil").args(["create", "-quiet", "-fs", "HFS+", "-volname", "Fake", "-srcfolder"]).arg(&app).arg(&dmg).status().map(|s| s.success()).unwrap_or(false);
        if made {
            match install_app(&dmg, &d.join("dest3"), false, &d.join("tmp"), &none) {
                Ok(_) => assert!(d.join("dest3/Fake.app/Contents/Info.plist").exists()),
                Err(e) => eprintln!("dmg install not possible here: {e}"),
            }
        } else {
            eprintln!("hdiutil create not possible here");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// curl helper with its config on stdin, SFTP against a closed port, the shortcut runner and Keychain-free paths.
    #[test]
    fn local_tools_for_real() {
        let d = scratch("tools");
        let f = d.join("hello.txt");
        std::fs::write(&f, "hi there").unwrap();
        assert_eq!(curl(&[], Some(&format!("url = {}\n", curl_quote(&format!("file://{}", f.display()))))).unwrap(), "hi there");
        assert!(curl(&["file:///no/such/file"], None).is_err());
        let e = upload_sftp("127.0.0.1", 1, "nobody", "/tmp/x", "", Path::new(""), "dg-no-such-secret", &[f.clone()], false, &d.join("tmp"), &|_, _| {}).unwrap_err();
        assert!(e.starts_with("SFTP connection failed"), "{e}");
        let e = upload_sftp("127.0.0.1", 1, "nobody", "", "", Path::new(""), "dg-no-such-secret", &[d.clone(), f.clone()], true, &d.join("tmp"), &|_, _| {}).unwrap_err();
        assert!(e.starts_with("You can only drop multiple files or a folder"), "{e}");
        let msg = run_shortcut("Spurline test shortcut that does not exist", &[]);
        assert!(msg.contains("could not be found") || msg.starts_with("Could not retrieve"), "{msg}");
        assert!(secret_get("dg-no-such-secret").is_none());
        assert_eq!(s3_region("s3.us-west-1.amazonaws.com"), "us-west-1");
        assert!(upload_s3("s3.amazonaws.com", "b", "k", "s", "", "", &[d.clone()], &|_, _| {}).unwrap_err().contains("folders not supported"));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Writes, reads, migrates and deletes test entries in the login Keychain, under the test-only
    /// services. Run with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn keychain_for_real() {
        assert!(KEYCHAIN_SERVICE.ends_with("selftest") && LEGACY_KEYCHAIN_SERVICE.ends_with("selftest"));
        struct Cleanup(&'static [&'static str]);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                for id in self.0 {
                    for svc in [KEYCHAIN_SERVICE, LEGACY_KEYCHAIN_SERVICE] {
                        let _ = Command::new("security").args(["delete-generic-password", "-s", svc, "-a", id]).output();
                    }
                }
            }
        }
        let _cleanup = Cleanup(&["dg-selftest", "dg-selftest-legacy"]);
        let id = "dg-selftest";
        secret_set(id, "pa\"ss w'rd").unwrap();
        assert_eq!(secret_get(id).as_deref(), Some("pa\"ss w'rd"));
        let _ = Command::new("security").args(["delete-generic-password", "-s", KEYCHAIN_SERVICE, "-a", id]).output();
        assert!(secret_get(id).is_none());
        // Legacy-only item: read through the fallback, copied to the new service, old one kept.
        let old = "dg-selftest-legacy";
        assert!(Command::new("security").args(["add-generic-password", "-U", "-s", LEGACY_KEYCHAIN_SERVICE, "-a", old, "-w", "legacy pw"]).status().unwrap().success());
        assert_eq!(secret_get(old).as_deref(), Some("legacy pw"));
        let read = |svc: &str| Command::new("security").args(["find-generic-password", "-s", svc, "-a", old, "-w"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&read(KEYCHAIN_SERVICE).stdout).trim_end(), "legacy pw");
        assert!(read(LEGACY_KEYCHAIN_SERVICE).status.success());
    }

    #[test]
    fn short_io_rules() {
        assert!(shortio_valid_url("https://example.com/a?b=1"));
        assert!(shortio_valid_url(" http://example.com "));
        for bad in ["example.com", "https://", "://x.com", "mailto:a@b.c", "", "not a url"] {
            assert!(!shortio_valid_url(bad), "{bad}");
        }
        let v: serde_json::Value = serde_json::from_str(&shortio_body("go.example.com", "https://x.com/?q=\"a\"")).unwrap();
        assert_eq!(v, serde_json::json!({ "domain": "go.example.com", "originalURL": "https://x.com/?q=\"a\"" }));
        assert_eq!(shortio_parse(r#"{"shortURL":"https://go.example.com/abc","id":"1"}"#).unwrap(), "https://go.example.com/abc");
        let fail = "Failed to shorten URL.\nCheck your API key and domain.";
        assert_eq!(shortio_parse(r#"{"error":"Unauthorized"}"#).unwrap_err(), fail);
        assert_eq!(shortio_parse("<html>garbage").unwrap_err(), fail);
    }

    /// Live services (needs the internet). Run with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn network_for_real() {
        let d = tiny_url("example.com", None).unwrap();
        let short = d.clipboard.unwrap();
        assert!(is_tinyurl(&short), "{short}");
        let back = tiny_url(&short, None).unwrap();
        assert_eq!(back.msg, "Expanded URL is now on clipboard");
        assert!(back.clipboard.unwrap().contains("example.com"));
        let dir = scratch("net");
        let png = dir.join("dot.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(&png).unwrap();
        // Wrong keys must come back as the services' own error text, not a crash.
        eprintln!("imgur: {:?}", upload_imgur("not-a-real-id", &[png.clone()], false, &dir).err());
        eprintln!("imgbb: {:?}", upload_imgbb("not-a-real-key", &[png.clone()], None, &|_, _| {}).err());
        eprintln!("tinify: {:?}", tinify("not-a-real-key", &[png.clone()], &Output::SourceFolder, &dir, &|_, _| {}).err());
        assert!(upload_imgur("not-a-real-id", &[png.clone()], false, &dir).is_err());
        assert!(upload_imgbb("not-a-real-key", &[png.clone()], None, &|_, _| {}).is_err());
        assert!(tinify("not-a-real-key", &[png], &Output::SourceFolder, &dir, &|_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn script_protocol() {
        let dir = std::env::temp_dir().join(format!("dg-script-{}", std::process::id()));
        let bundle = dir.join("Test.dzbundle");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("action.py"), "# Name: Test Action\n# Events: Clicked, Dragged\nimport dz\ndef dragged():\n    dz.begin('Working')\n    dz.percent(50)\n    dz.url('https://e.com/' + str(len(items)))\n    dz.finish('All done\\nok')\n").unwrap();
        assert_eq!(bundle_value(&bundle, "Name").as_deref(), Some("Test Action"));
        let seen = Mutex::new(vec![]);
        let d = run_script(&bundle, &[PathBuf::from("/a"), PathBuf::from("/b")], false, &dir.join("support"), &|l, p| seen.lock().unwrap().push((l, p))).unwrap();
        assert_eq!(d.msg, "All done\nok");
        assert_eq!(d.clipboard.as_deref(), Some("https://e.com/2"));
        assert!(seen.lock().unwrap().iter().any(|(_, p)| *p == Some(Some(0.5))));
        std::fs::write(bundle.join("action.py"), "import dz\ndef clicked():\n    dz.fail('Nope')\n").unwrap();
        assert_eq!(run_script(&bundle, &[], false, &dir.join("support"), &|_, _| {}).err().unwrap(), "Nope");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The original app's own Ruby and Python sample actions, run unchanged through our runner.
    #[test]
    fn original_templates_run() {
        let base = Path::new("/Applications/Dropzone 5.app/Contents/Actions");
        let support = scratch("templates");
        for t in ["Custom Action Ruby Template.dzbundle", "Custom Action Python Template.dzbundle"] {
            let b = base.join(t);
            if !b.exists() {
                continue;
            }
            let d = run_script(&b, &[PathBuf::from("/tmp/a.txt")], false, &support, &|_, _| {}).unwrap_or_else(|e| panic!("{t}: {e}"));
            assert_eq!(d.msg, "Task Complete", "{t}");
            assert_eq!(d.clipboard.as_deref(), Some("Here's some output which will be placed on the clipboard"), "{t}");
            let c = run_script(&b, &[], false, &support, &|_, _| {}).unwrap_or_else(|e| panic!("{t}: {e}"));
            assert_eq!((c.msg.as_str(), c.clipboard), ("You clicked me!", None), "{t}");
        }
        let _ = std::fs::remove_dir_all(support);
    }

    #[test]
    fn unique_dest_and_moves() {
        let dir = std::env::temp_dir().join(format!("dropgrid-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        assert_eq!(unique_dest(&dir, "a.txt"), dir.join("a 2.txt"));
        copy_recursive(&dir.join("a.txt"), &unique_dest(&dir.join("out"), "a.txt")).unwrap();
        move_item(&dir.join("a.txt"), &unique_dest(&dir.join("out"), "a.txt")).unwrap();
        assert!(dir.join("out/a.txt").exists() && dir.join("out/a 2.txt").exists() && !dir.join("a.txt").exists());
        // Replace: the new content wins and the set-aside old copy is gone.
        std::fs::write(dir.join("b.txt"), "new").unwrap();
        transfer(&dir.join("b.txt"), &dir.join("out/a.txt"), true).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("out/a.txt")).unwrap(), "new");
        assert_eq!(std::fs::read_dir(dir.join("out")).unwrap().count(), 2);
        // A failed replace puts the old item back.
        assert!(transfer(&dir.join("missing.txt"), &dir.join("out/a.txt"), false).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("out/a.txt")).unwrap(), "new");
        assert_eq!(short_folder(Path::new("/x/abcdefghijklmnopqrstuvwxyz0123456789")), "abcdefghijklmnopqrstuvwxyz0123...");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_falls_back_to_the_old_name() {
        let d = scratch("store");
        let (new, old) = (d.join("spurline/grids.json"), d.join("drop-grid/grids.json"));
        assert_eq!(read_store(&new, &old), None);
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "old").unwrap();
        assert_eq!(read_store(&new, &old), Some(("old".into(), true)));
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&new, "new").unwrap();
        assert_eq!(read_store(&new, &old), Some(("new".into(), false)));
        let _ = std::fs::remove_dir_all(d);
    }

    /// "한글" decomposed (NFD), as macOS writes it, and precomposed (NFC).
    const HANGUL_NFD: &str = "\u{1112}\u{1161}\u{11AB}\u{1100}\u{1173}\u{11AF}";
    const HANGUL_NFC: &str = "\u{D55C}\u{AE00}";

    fn names_in(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }

    #[test]
    fn fix_korean_names_for_real() {
        assert_eq!(nfc(HANGUL_NFD), HANGUL_NFC);
        let d = scratch("nfc");
        let folder = d.join(format!("{HANGUL_NFD} 폴더"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{HANGUL_NFD}.txt")), "x").unwrap();
        std::fs::write(d.join("plain.txt"), "y").unwrap();
        let done = fix_korean_names(&[folder.clone(), d.join("plain.txt")]);
        assert_eq!(done.msg, "Fixed 2 names");
        assert_eq!(names_in(&d), ["plain.txt".to_string(), format!("{HANGUL_NFC} 폴더")]);
        let fixed = d.join(format!("{HANGUL_NFC} 폴더"));
        assert_eq!(names_in(&fixed), [format!("{HANGUL_NFC}.txt")]);
        assert_eq!(std::fs::read_to_string(fixed.join(format!("{HANGUL_NFC}.txt"))).unwrap(), "x");
        assert_eq!(fix_korean_names(&[fixed]).msg, "Nothing to fix");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn zip_rules() {
        for junk in [".DS_Store", "__MACOSX", "._a.txt", "Icon\r"] {
            assert!(zip_junk(junk), "{junk:?}");
        }
        assert!(!zip_junk("Icon") && !zip_junk("a.txt") && !zip_junk(".env"));
        assert_eq!(zip_name(HANGUL_NFD, true), (vec![199, 209, 177, 219], false));
        assert_eq!(zip_name("a😀", true), ("a😀".as_bytes().to_vec(), true));
        assert_eq!(zip_name(HANGUL_NFD, false), (HANGUL_NFC.as_bytes().to_vec(), true));
        // 2026-12-07 09:15:02 UTC.
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_796_634_902);
        assert_eq!(dos_time(t, 0), (9 << 11 | 15 << 5 | 1, (2026 - 1980) << 9 | 12 << 5 | 7));
        assert_eq!(dos_time(std::time::UNIX_EPOCH, 0), (0, 1 << 5 | 1));
        assert!(line_of(&Kind::FixKoreanNames) == Line::Files && line_of(&Kind::ZipForWindows { cp949: false, out: Output::SourceFolder }) == Line::Files);
    }

    /// A zip of a folder with an NFD Korean name: NFC entry names with the UTF-8 flag, junk left out, readable by unzip.
    #[test]
    fn zip_for_windows_for_real() {
        let d = scratch("zip");
        let src = d.join(HANGUL_NFD);
        std::fs::create_dir_all(src.join("__MACOSX")).unwrap();
        std::fs::write(src.join(format!("{HANGUL_NFD}.txt")), "hello hello hello").unwrap();
        std::fs::write(src.join(".DS_Store"), "junk").unwrap();
        std::fs::write(src.join("._x"), "junk").unwrap();
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let done = zip_for_windows(&[src.clone()], &out, false, false, &|_, _| {}).unwrap();
        let zip = out.join(format!("{HANGUL_NFC}.zip"));
        assert_eq!(done.msg, format!("Created {HANGUL_NFC}.zip"));
        let b = std::fs::read(&zip).unwrap();
        // Local headers: flags at +6, name length at +26, name at +30.
        let mut names = vec![];
        let mut at = 0;
        while b[at..].starts_with(&0x0403_4b50u32.to_le_bytes()) {
            let flags = u16::from_le_bytes([b[at + 6], b[at + 7]]);
            assert_eq!(flags & 1 << 11, 1 << 11);
            let (csize, nlen) = (u32::from_le_bytes(b[at + 18..at + 22].try_into().unwrap()) as usize, u16::from_le_bytes([b[at + 26], b[at + 27]]) as usize);
            names.push(String::from_utf8(b[at + 30..at + 30 + nlen].to_vec()).unwrap());
            at += 30 + nlen + csize;
        }
        assert_eq!(names, [format!("{HANGUL_NFC}/"), format!("{HANGUL_NFC}/{HANGUL_NFC}.txt")]);
        if Path::new("/usr/bin/unzip").exists() {
            let o = Command::new("/usr/bin/unzip").arg("-t").arg(&zip).output().unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
        }
        // A second zip of the same item gets a numbered name instead of replacing the first.
        zip_for_windows(&[src], &out, true, false, &|_, _| {}).unwrap();
        assert!(out.join(format!("{HANGUL_NFC} 2.zip")).exists());
        let _ = std::fs::remove_dir_all(d);
    }

    /// A minimal valid one-page PDF with a correct xref table.
    fn tiny_pdf(text: &str) -> Vec<u8> {
        let stream = format!("BT /F1 24 Tf 20 50 Td ({text}) Tj ET");
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![];
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
        for o in offsets {
            out.extend(format!("{o:010} 00000 n \n").bytes());
        }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).bytes());
        out
    }

    #[test]
    fn merge_pdfs_rules() {
        let f = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(pdf_inputs(&f(&["/a.PDF", "/b.txt", "/c.pdf"])).unwrap(), f(&["/a.PDF", "/c.pdf"]));
        assert_eq!(pdf_inputs(&f(&["/a.pdf", "/b.txt"])).unwrap_err(), "Drag at least two PDFs");
        assert_eq!(merged_name("20261207-091502", 42), "Merged-20261207-091502-000042.pdf");
        assert_eq!([numbered_pdf(1, 3), numbered_pdf(1, 12), numbered_pdf(12, 12), numbered_pdf(7, 100)], ["1.pdf", "01.pdf", "12.pdf", "007.pdf"]);
        let good = tiny_pdf("A");
        assert_eq!((pdf_problem(&good), pdf_page_count(&good)), (None, 1));
        assert_eq!(pdf_problem(b"hello, not a pdf"), Some("Could not read this PDF"));
        assert_eq!(pdf_problem(b"%PDF-1.4\n1 0 obj << /Type /Pages /Kids [] /Count 0 >> endobj"), Some("This PDF has no pages"));
        let locked = |p: &str| [good.clone(), format!("6 0 obj << /Filter /Standard /V 1 /R 2 /P {p} >> endobj trailer << /Encrypt 6 0 R >>").into_bytes(), b"<< /Type /Annot /P 3 0 R >>".to_vec()].concat();
        assert_eq!(pdf_permissions(&locked("-4")), Some(-4));
        assert_eq!(pdf_problem(&locked("-4")), Some("Password protected – unlock this PDF first"));
        assert_eq!(pdf_problem(&locked("-64")), Some("This PDF does not allow copying pages"));
    }

    #[test]
    fn merge_pdfs_with_join() {
        if !Path::new(PDF_JOIN).exists() {
            return;
        }
        let dir = scratch("merge");
        let (a, b) = (dir.join("a.pdf"), dir.join("b.pdf"));
        std::fs::write(&a, tiny_pdf("A")).unwrap();
        std::fs::write(&b, tiny_pdf("B")).unwrap();
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let d = merge_pdfs(&[a.clone(), b.clone()], &out, Path::new(PDF_JOIN), true).unwrap();
        let made = d.dropbar[0].clone();
        assert_eq!(d.msg, format!("Created {}", file_name(&made)));
        assert!(file_name(&made).starts_with("Merged-") && made.parent() == Some(out.as_path()));
        let bytes = std::fs::read(&made).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        if find_bytes(&bytes, b"/ObjStm").is_none() {
            assert_eq!(pdf_page_count(&bytes), 2);
        }
        assert!(a.exists() && b.exists(), "originals are kept");
        // A failing join leaves no output behind.
        assert_eq!(merge_pdfs(&[a, b], &out, Path::new("/usr/bin/false"), false).unwrap_err(), "Merge failed");
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
