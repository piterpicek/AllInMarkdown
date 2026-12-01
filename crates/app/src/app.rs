//! Keadaan aplikasi, perintah, tab, dan tata letak utama.
use aim_core::i18n::{tr, trf};
use crate::{
    buffer::{Pos, Sel},
    dialogs,
    doc::{Doc, Live},
    editor::Opts,
    images::{self, Images},
    ops, panels,
    preview::{Act, Ctx, View},
    store::{self, Mode, Saved, Store},
    theme,
};
use aim_core::{assets, convert, repo, textfile};
use eframe::egui::{self, vec2, Color32, Id, Key, KeyboardShortcut, Modifiers, Sense, Stroke};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Dup,
    DelLine,
    LineUp,
    LineDown,
    Join,
    SplitL,
    Transpose,
    BlankAbove,
    BlankBelow,
    SortAsc,
    SortDesc,
    SortNum,
    Reverse,
    Dedup,
    NoEmpty,
    Upper,
    Lower,
    Proper,
    Sentence,
    Invert,
    TrimEnd,
    TrimStart,
    TrimBoth,
    TabToSpace,
    SpaceToTab,
    Indent,
    Outdent,
    Comment,
    BlockComment,
    DateShort,
    DateLong,
    CopyPath,
    CopyName,
    CopyDir,
    Mark,
    MarkNext,
    MarkPrev,
    MarkClear,
    Brace,
    SelNext,
    SelAll,
    SelectAll,
    Complete,
    ReadOnly,
    FindSel,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Op(Op),
    Full,
    OnTop,
    Guides,
    FindNext,
    FindPrev,

    New,
    Open,
    OpenDir,
    Save,
    SaveAs,
    SaveAll,
    Close,
    CloseAll,
    Exit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Find,
    Replace,
    FindFiles,
    Goto,
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    Image,
    H(usize),
    Bullet,
    Number,
    Task,
    Quote,
    CodeBlock,
    Table,
    FormatTable,
    /// 0 baris bawah, 1 hapus baris, 2 kolom kanan, 3 hapus kolom
    TableOp(u8),
    Rule,
    Alert(usize),
    Details,
    Math,
    Toc,
    Mode(Mode),
    Sidebar,
    Wrap,
    Numbers,
    Whitespace,
    Dark,
    ZoomIn,
    ZoomOut,
    Zoom0,
    Convert,
    Scaffold,
    Check,
    Collect,
    Repo,
    Palette,
    About,
    NextTab,
    PrevTab,
    Autosave,
    Prefs,
    Assoc,
}

/// (perintah, nama, pintasan)
pub fn commands() -> Vec<(Cmd, &'static str, Option<KeyboardShortcut>)> {
    use Cmd::*;
    let c = |k| Some(KeyboardShortcut::new(Modifiers::COMMAND, k));
    let cs = |k| Some(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k));
    let ca = |k| Some(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, k));
    let al = |k| Some(KeyboardShortcut::new(Modifiers::ALT, k));
    vec![
        (Cmd::Op(self::Op::Dup), "Duplicate line", None),
        (Cmd::Op(self::Op::DelLine), "Delete line", None),
        (Cmd::Op(self::Op::LineUp), "Move line up", None),
        (Cmd::Op(self::Op::LineDown), "Move line down", None),
        (Cmd::Op(self::Op::Join), "Join lines", c(Key::J)),
        (Cmd::Op(self::Op::SplitL), "Split lines", None),
        (Cmd::Op(self::Op::Transpose), "Swap with previous line", c(Key::T)),
        (Cmd::Op(self::Op::BlankAbove), "Insert blank line above", None),
        (Cmd::Op(self::Op::BlankBelow), "Insert blank line below", None),
        (Cmd::Op(self::Op::SortAsc), "Sort lines ascending", None),
        (Cmd::Op(self::Op::SortDesc), "Sort lines descending", None),
        (Cmd::Op(self::Op::SortNum), "Sort lines as numbers", None),
        (Cmd::Op(self::Op::Reverse), "Reverse line order", None),
        (Cmd::Op(self::Op::Dedup), "Remove duplicate lines", None),
        (Cmd::Op(self::Op::NoEmpty), "Remove empty lines", None),
        (Cmd::Op(self::Op::Upper), "UPPERCASE", cs(Key::U)),
        (Cmd::Op(self::Op::Lower), "lowercase", c(Key::U)),
        (Cmd::Op(self::Op::Proper), "Proper Case", al(Key::U)),
        (Cmd::Op(self::Op::Sentence), "Sentence case", ca(Key::U)),
        (Cmd::Op(self::Op::Invert), "Invert case", None),
        (Cmd::Op(self::Op::TrimEnd), "Trim trailing space", None),
        (Cmd::Op(self::Op::TrimStart), "Trim leading space", None),
        (Cmd::Op(self::Op::TrimBoth), "Trim leading and trailing space", None),
        (Cmd::Op(self::Op::TabToSpace), "Tabs to spaces", None),
        (Cmd::Op(self::Op::SpaceToTab), "Leading spaces to tabs", None),
        (Cmd::Op(self::Op::Indent), "Increase indent", None),
        (Cmd::Op(self::Op::Outdent), "Decrease indent", None),
        (Cmd::Op(self::Op::Comment), "Toggle line comment", c(Key::Q)),
        (Cmd::Op(self::Op::BlockComment), "Toggle block comment", None),
        (Cmd::Op(self::Op::DateShort), "Date and time (short)", None),
        (Cmd::Op(self::Op::DateLong), "Date and time (long)", None),
        (Cmd::Op(self::Op::CopyPath), "Copy full path", None),
        (Cmd::Op(self::Op::CopyName), "Copy file name", None),
        (Cmd::Op(self::Op::CopyDir), "Copy folder path", None),
        (Cmd::Op(self::Op::Mark), "Toggle bookmark", Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::F2))),
        (Cmd::Op(self::Op::MarkNext), "Next bookmark", Some(KeyboardShortcut::new(Modifiers::NONE, Key::F2))),
        (Cmd::Op(self::Op::MarkPrev), "Previous bookmark", Some(KeyboardShortcut::new(Modifiers::SHIFT, Key::F2))),
        (Cmd::Op(self::Op::MarkClear), "Clear all bookmarks", None),
        (Cmd::Op(self::Op::Brace), "Go to matching brace", c(Key::M)),
        (Cmd::Op(self::Op::SelNext), "Select next occurrence", cs(Key::D)),
        (Cmd::Op(self::Op::SelAll), "Select all occurrences", ca(Key::D)),
        (Cmd::Op(self::Op::SelectAll), "Select all", None),
        (Cmd::Op(self::Op::Complete), "Complete word", None),
        (Cmd::Op(self::Op::ReadOnly), "Read-only", None),
        (Cmd::Op(self::Op::FindSel), "Find selection, next", Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::F3))),
        (Full, "Full screen", Some(KeyboardShortcut::new(Modifiers::NONE, Key::F11))),
        (OnTop, "Always on top", None),
        (Guides, "Indent guides", None),
        (FindNext, "Find next", None),
        (FindPrev, "Find previous", None),
        (New, "New", c(Key::N)),
        (Open, "Open file…", c(Key::O)),
        (OpenDir, "Open folder…", cs(Key::O)),
        (SaveAs, "Save as…", cs(Key::S)),
        (SaveAll, "Save all", ca(Key::S)),
        (Save, "Save", c(Key::S)),
        (Close, "Close tab", c(Key::W)),
        (CloseAll, "Close all tabs", cs(Key::W)),
        (Exit, "Exit", None),
        (Cut, "Cut", None),
        (Copy, "Copy", None),
        (Paste, "Paste", None),
        (Undo, "Undo", None),
        (Redo, "Redo", None),
        (FindFiles, "Find in files…", cs(Key::F)),
        (Find, "Find…", c(Key::F)),
        (Replace, "Replace…", c(Key::H)),
        (Goto, "Go to line…", c(Key::G)),
        (Palette, "Command palette…", cs(Key::P)),
        (Bold, "Bold", c(Key::B)),
        (Italic, "Italic", c(Key::I)),
        (Strike, "Strikethrough", cs(Key::X)),
        (Code, "Inline code", c(Key::E)),
        (Link, "Link", c(Key::K)),
        (Image, "Insert image into assets…", cs(Key::I)),
        (H(1), "Heading 1", c(Key::Num1)),
        (H(2), "Heading 2", c(Key::Num2)),
        (H(3), "Heading 3", c(Key::Num3)),
        (H(4), "Heading 4", c(Key::Num4)),
        (H(0), "Plain paragraph", c(Key::Num7)),
        (Bullet, "Bullet list", cs(Key::Num8)),
        (Number, "Numbered list", cs(Key::Num7)),
        (Task, "Task list", cs(Key::Num9)),
        (Quote, "Quote", cs(Key::Q)),
        (CodeBlock, "Code block", cs(Key::K)),
        (Table, "Table…", cs(Key::T)),
        (FormatTable, "Format table", None),
        (TableOp(0), "Insert row below", None),
        (TableOp(1), "Delete row", None),
        (TableOp(2), "Insert column right", None),
        (TableOp(3), "Delete column", None),
        (Rule, "Horizontal rule", None),
        (Alert(0), "Alert: Note", None),
        (Alert(1), "Alert: Tip", None),
        (Alert(2), "Alert: Important", None),
        (Alert(3), "Alert: Warning", None),
        (Alert(4), "Alert: Caution", None),
        (Details, "Collapsible section (details)", None),
        (Math, "Formula", None),
        (Toc, "Table of contents (create/update)", None),
        (Mode(store::Mode::Editor), "View: Editor (WYSIWYG)", ca(Key::Num5)),
        (Mode(store::Mode::Source), "View: Source", ca(Key::Num1)),
        (Mode(store::Mode::Split), "View: Split", ca(Key::Num2)),
        (Mode(store::Mode::Live), "View: Live (block WYSIWYG)", ca(Key::Num3)),
        (Mode(store::Mode::Read), "View: Read", ca(Key::Num4)),
        (Sidebar, "Side panel", c(Key::Backslash)),
        (Wrap, "Word wrap", None),
        (Numbers, "Line numbers", None),
        (Whitespace, "Show whitespace", None),
        (Dark, "Dark theme", None),
        (Autosave, "Autosave", None),
        (ZoomIn, "Zoom in", c(Key::Equals)),
        (ZoomOut, "Zoom out", c(Key::Minus)),
        (Zoom0, "Reset zoom", c(Key::Num0)),
        (Convert, "Convert PDF to Markdown…", cs(Key::M)),
        (Scaffold, "Create repository structure (README, docs, assets)…", None),
        (Check, "Check links & assets", None),
        (Collect, "Collect document images into assets", None),
        (Repo, "Repository view", cs(Key::R)),
        (PrevTab, "Previous tab", Some(KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab))),
        (NextTab, "Next tab", Some(KeyboardShortcut::new(Modifiers::CTRL, Key::Tab))),
        (Prefs, "Preferences…", None),
        (Assoc, "Default app for .md…", None),
        (About, "About", None),
    ]
}

/// Pintasan yang ditangani langsung oleh editor (hanya untuk ditampilkan di menu).
pub fn shown_key(c: Cmd) -> &'static str {
    match c {
        Cmd::Undo => "Ctrl+Z",
        Cmd::Redo => "Ctrl+Y",
        Cmd::Cut => "Ctrl+X",
        Cmd::Copy => "Ctrl+C",
        Cmd::Paste => "Ctrl+V",
        Cmd::FindNext => "F3",
        Cmd::FindPrev => "Shift+F3",
        Cmd::Op(Op::Dup) => "Ctrl+D",
        Cmd::Op(Op::DelLine) => "Ctrl+L",
        Cmd::Op(Op::LineUp) => "Ctrl+Shift+Up",
        Cmd::Op(Op::LineDown) => "Ctrl+Shift+Down",
        Cmd::Op(Op::SplitL) => "Ctrl+I",
        Cmd::Op(Op::BlankAbove) => "Ctrl+Alt+Enter",
        Cmd::Op(Op::BlankBelow) => "Ctrl+Alt+Shift+Enter",
        Cmd::Op(Op::Indent) => "Tab",
        Cmd::Op(Op::Outdent) => "Shift+Tab",
        Cmd::Op(Op::SelectAll) => "Ctrl+A",
        Cmd::Op(Op::Complete) => "Ctrl+Space",
        _ => "",
    }
}

#[derive(Default)]
pub struct FindBar {
    pub open: bool,
    pub replace: bool,
    pub q: String,
    pub with: String,
    pub case: bool,
    pub word: bool,
    pub regex: bool,
    /// \\n, \\t, \\r dikenali
    pub ext: bool,
    pub focus: bool,
    pub err: String,
    key: (u64, u64, String),
    pub hits: Vec<(Pos, Pos)>,
}
/// "\\n" -> baris baru, dst.
pub fn unescape(s: &str) -> String {
    s.replace("\\\\", "\u{1}").replace("\\n", "\n").replace("\\t", "\t").replace("\\r", "").replace('\u{1}', "\\")
}

impl FindBar {
    pub fn build(&self) -> Result<regex::Regex, String> {
        let mut s = if self.regex { self.q.clone() } else { regex::escape(&if self.ext { unescape(&self.q) } else { self.q.clone() }) };
        if self.word {
            s = format!(r"\b(?:{s})\b");
        }
        regex::RegexBuilder::new(&s).case_insensitive(!self.case).multi_line(true).size_limit(10 << 20).build().map_err(|e| e.to_string().lines().last().unwrap_or("").to_string())
    }
}

pub enum Modal {
    CloseTab(u64),
    Goto(String),
    Link(String),
    Palette(String, usize),
    Table(usize, usize),
    Rename(PathBuf, String),
    NewFile(PathBuf, String, bool),
    Delete(PathBuf),
    Scaffold(PathBuf, String),
    About,
    Prefs,
    Assoc,
    ReplaceFiles(usize),
    Convert(ConvertDlg),
}

/// Status aplikasi bawaan, disegarkan berkala selama dialognya terbuka.
#[derive(Default)]
pub struct AssocState {
    pub at: Option<Instant>,
    pub registered: Option<PathBuf>,
    /// (ekstensi, nama aplikasi bawaan, apakah aplikasi ini)
    pub exts: Vec<(&'static str, Option<String>, bool)>,
}
impl AssocState {
    pub fn poll(&mut self) {
        if self.at.map(|t| t.elapsed() < Duration::from_millis(1500)).unwrap_or(false) {
            return;
        }
        self.at = Some(Instant::now());
        use aim_core::platform as win;
        let exe = std::env::current_exe().unwrap_or_default();
        self.registered = win::registered_exe();
        self.exts = win::EXTS
            .iter()
            .map(|e| {
                let d = win::default_app(e);
                let me = d.as_ref().map(|d| win::same_file(&d.0, &exe)).unwrap_or(false);
                (*e, d.map(|d| d.1), me)
            })
            .collect();
    }
}
pub fn is_default_md() -> bool {
    std::env::current_exe().map(|e| aim_core::platform::is_default(".md", &e)).unwrap_or(false)
}

pub struct ConvertDlg {
    pub files: Vec<PathBuf>,
    pub out: PathBuf,
    pub root: PathBuf,
    pub pages: String,
    pub password: String,
    pub opt: aim_core::pdf::Options,
    pub open_after: bool,
    pub err: String,
}

pub enum ConvMsg {
    Progress(usize, usize, usize),
    File(usize, Result<convert::Done, String>),
    End,
}
pub struct ConvRun {
    pub files: Vec<PathBuf>,
    pub results: Vec<Option<Result<convert::Done, String>>>,
    pub cur: (usize, usize, usize),
    pub cancel: Arc<AtomicBool>,
    pub rx: Receiver<ConvMsg>,
    pub done: bool,
    pub open_after: bool,
}

pub struct Home {
    pub dir: PathBuf,
    pub view: View,
    pub readme: Option<PathBuf>,
    pub loaded: Option<Instant>,
    pub entries: Vec<(PathBuf, bool, u64, Option<std::time::SystemTime>)>,
}

#[derive(Default)]
pub struct Search {
    pub q: String,
    pub with: String,
    pub case: bool,
    pub results: Vec<(PathBuf, usize, String)>,
    pub rx: Option<Receiver<(PathBuf, usize, String)>>,
    pub stop: Arc<AtomicBool>,
    pub focus: bool,
}

pub struct App {
    pub st: Store,
    pub docs: Vec<Doc>,
    pub active: usize,
    pub home: Option<Home>,
    pub home_active: bool,
    pub images: Images,
    pub find: FindBar,
    pub modal: Option<Modal>,
    pub status: (String, Instant),
    pub tree: panels::Tree,
    pub search: Search,
    pub report: Option<(PathBuf, assets::Report)>,
    pub asset_filter: String,
    pub asset_list: (Option<Instant>, Vec<PathBuf>),
    pub conv: Option<ConvRun>,
    pub langs: Vec<(String, String)>,
    pub assoc: AssocState,
    pub ask_default: bool,
    pub main_asc: crate::fallback::Main,
    pub full: bool,
    pub on_top: bool,
    uid: u64,
    theme_set: Option<bool>,
    hwnd: Option<isize>,
    frames: u32,
    last_poll: Instant,
    last_session: Instant,
    last_sig: u64,
    title: String,
    win: Option<[f32; 2]>,
    closing: bool,
    /// None: kunci instans gagal, sesi tidak ditulis
    inst: Option<crate::instance::Instance>,
    opens: Option<Receiver<Vec<PathBuf>>>,
    /// berkas dari Finder (macOS)
    finder: Option<Receiver<Vec<PathBuf>>>,
    #[cfg(any(debug_assertions, feature = "drive"))]
    drive: Option<crate::drive::Drive>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, st: Store, args: Vec<PathBuf>, inst: Option<crate::instance::Instance>, finder: Option<Receiver<Vec<PathBuf>>>) -> App {
        let asc = theme::install_fonts(&cc.egui_ctx, &st.font_read, &st.font_mono);
        let main_asc = Arc::new(std::sync::RwLock::new(asc));
        // ganti penyedia bawaan dengan yang menyejajarkan garis dasar
        cc.egui_ctx.set_font_providers(vec![Arc::new(crate::fallback::Aligned::new(main_asc.clone()))]);
        theme::apply(&cc.egui_ctx, st.dark);
        aim_core::i18n::load(&aim_core::i18n::dirs(&store::dir()), &st.lang);
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut a = App {
            docs: vec![],
            active: st.active,
            home: None,
            home_active: false,
            images: Images::new(),
            find: FindBar::default(),
            modal: None,
            status: (String::new(), Instant::now()),
            tree: Default::default(),
            search: Default::default(),
            report: None,
            asset_filter: String::new(),
            asset_list: (None, vec![]),
            conv: None,
            assoc: AssocState::default(),
            main_asc,
            full: false,
            on_top: false,
            ask_default: st.check_default && !is_default_md(),
            langs: aim_core::i18n::list(&aim_core::i18n::dirs(&store::dir())),
            // unik lintas sesi agar berkas cadangan tidak saling menimpa
            uid: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(1),
            theme_set: None,
            hwnd: crate::titlebar::hwnd(cc),
            frames: 0,
            last_poll: Instant::now(),
            last_session: Instant::now(),
            last_sig: 0,
            title: String::new(),
            win: None,
            closing: false,
            opens: inst.as_ref().and_then(|i| i.listen(cc.egui_ctx.clone())),
            finder,
            inst,
            #[cfg(any(debug_assertions, feature = "drive"))]
            drive: crate::drive::Drive::from_env(),
            st,
        };
        // pulihkan sesi
        for s in a.st.docs.clone() {
            let uid = a.next_uid();
            let backup = s.backup.as_ref().and_then(|b| textfile::load(&store::backup_dir().join(b)).ok());
            let mut d = match &s.path {
                Some(p) => match Doc::open(uid, p, s.mode) {
                    Ok(d) => d,
                    Err(_) if backup.is_some() => {
                        let mut d = Doc::new(uid, &s.name, "", s.mode);
                        d.path = Some(p.clone());
                        d
                    }
                    Err(_) => continue,
                },
                None if backup.is_some() => Doc::new(uid, &s.name, "", s.mode),
                None => continue,
            };
            if let Some((t, ..)) = backup {
                d.buf.set_text(&t);
                d.buf.mark_dirty();
            }
            let line = s.line.min(d.buf.lines.len() - 1);
            d.buf.sel = Sel::at(Pos::new(line, 0));
            d.ed.reveal = true;
            d.ed.center = true;
            a.docs.push(d);
        }
        if let Some(w) = a.st.workspace.clone().filter(|w| w.is_dir()) {
            a.set_home(&w);
        } else {
            a.st.workspace = None;
        }
        for p in args {
            let p = std::path::absolute(&p).unwrap_or(p);
            if p.is_dir() {
                a.open_dir(&p);
            } else {
                a.open(&p);
            }
        }
        if a.docs.is_empty() {
            if a.home.is_some() {
                a.home_active = true;
            } else {
                a.new_doc();
            }
        }
        a.active = a.active.min(a.docs.len().saturating_sub(1));
        a
    }
    pub fn next_uid(&mut self) -> u64 {
        self.uid += 1;
        self.uid
    }
    pub fn ws(&self) -> Option<PathBuf> {
        self.st.workspace.clone()
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.status = (s.into(), Instant::now());
    }
    pub fn new_doc(&mut self) {
        let n = (1..).find(|n| !self.docs.iter().any(|d| d.path.is_none() && d.name == trf("new {0}", &[&n]))).unwrap();
        let uid = self.next_uid();
        let m = self.st.mode;
        self.docs.push(Doc::new(uid, &trf("new {0}", &[&n]), "", m));
        self.active = self.docs.len() - 1;
        self.home_active = false;
    }
    pub fn doc(&mut self) -> Option<&mut Doc> {
        if self.home_active { None } else { self.docs.get_mut(self.active) }
    }

    pub fn open(&mut self, p: &Path) -> bool {
        if p.is_dir() {
            self.open_dir(p);
            return true;
        }
        if convert::find(p).is_some() {
            self.convert_dialog(vec![p.to_path_buf()]);
            return true;
        }
        if assets::is_image(p) {
            panels::shell_open(p);
            return true;
        }
        let same = |d: &Doc| d.path.as_deref().map(|q| q == p || std::fs::canonicalize(q).ok().zip(std::fs::canonicalize(p).ok()).map(|(a, b)| a == b).unwrap_or(false)).unwrap_or(false);
        if let Some(i) = self.docs.iter().position(same) {
            self.active = i;
            self.home_active = false;
            return true;
        }
        let uid = self.next_uid();
        match Doc::open(uid, p, self.st.mode) {
            Ok(d) => {
                // ganti dokumen kosong awal
                if self.docs.len() == 1 && self.docs[0].path.is_none() && !self.docs[0].buf.dirty() && self.docs[0].buf.len_bytes() == 0 {
                    self.docs.clear();
                }
                self.docs.push(d);
                self.active = self.docs.len() - 1;
                self.home_active = false;
                store::push_recent(&mut self.st.recent, p);
                true
            }
            Err(e) => {
                self.say(trf("Could not open {0}: {1}", &[&p.display(), &e]));
                false
            }
        }
    }
    pub fn open_dir(&mut self, p: &Path) {
        self.st.workspace = Some(p.to_path_buf());
        store::push_recent(&mut self.st.recent_dirs, p);
        self.tree = Default::default();
        self.asset_list.0 = None;
        self.report = None;
        self.set_home(p);
        self.home_active = true;
    }
    pub fn set_home(&mut self, dir: &Path) {
        self.home = Some(Home { dir: dir.to_path_buf(), view: View::default(), readme: None, loaded: None, entries: vec![] });
    }

    pub fn save_at(&mut self, i: usize, ask: bool) -> bool {
        let Some(d) = self.docs.get(i) else { return false };
        if ask || d.path.is_none() {
            let first = d.buf.lines.iter().find(|l| !l.trim().is_empty()).map(|l| assets::slug(l.trim_start_matches(['#', ' ']))).unwrap_or("dokumen".into());
            let name = d.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or(format!("{first}.md"));
            let mut dlg = rfd::FileDialog::new().set_file_name(name).add_filter("Markdown", &["md", "markdown"]).add_filter(tr("All"), &["*"]);
            let dir = d.path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf())).or(self.ws());
            if let Some(x) = dir {
                dlg = dlg.set_directory(x);
            }
            let Some(p) = dlg.save_file() else { return false };
            let d = &mut self.docs[i];
            d.name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            d.path = Some(p.clone());
            d.view.rev = 0;
            store::push_recent(&mut self.st.recent, &p);
        }
        let d = &mut self.docs[i];
        match d.save() {
            Ok(_) => {
                let m = trf("Saved: {0}", &[&d.name]);
                self.say(m);
                self.tree.refresh();
                true
            }
            Err(e) => {
                self.say(trf("Could not save: {0}", &[&e]));
                false
            }
        }
    }
    pub fn close_at(&mut self, i: usize, force: bool) {
        let Some(d) = self.docs.get(i) else { return };
        if !force && d.buf.dirty() && !(d.path.is_none() && d.buf.len_bytes() == 0) {
            self.active = i;
            self.home_active = false;
            self.modal = Some(Modal::CloseTab(d.uid));
            return;
        }
        let _ = std::fs::remove_file(store::backup_dir().join(format!("{}.txt", self.docs[i].uid)));
        self.docs.remove(i);
        if self.active > i || self.active >= self.docs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.docs.is_empty() {
            if self.home.is_some() {
                self.home_active = true;
            } else {
                self.new_doc();
            }
        }
    }

    /// Simpan byte gambar ke assets milik dokumen aktif; kembalikan URL relatif.
    fn doc_assets(&self) -> Result<(PathBuf, PathBuf, String), String> {
        let d = self.docs.get(self.active).ok_or(tr("no document"))?;
        let p = d.path.as_ref().ok_or(tr("Save the document first so images can go into the assets folder"))?;
        let ws = self.ws();
        Ok((d.root(ws.as_deref()), d.dir(ws.as_deref()), p.file_stem().unwrap_or_default().to_string_lossy().into_owned()))
    }
    pub fn insert_text(&mut self, t: &str) {
        if let Some(d) = self.doc() {
            if let Some(l) = &mut d.live {
                l.text.push_str(t);
                d.live_apply();
            } else if d.mode == Mode::Editor && d.is_md() {
                if !d.rich.active() {
                    let e = d.buf.text().trim_end().len();
                    d.rich_virt(e, "");
                }
                if t.contains("![") { d.rich_insert_md(t) } else { d.rich_paste(t) }
                d.rich.focus = true;
            } else {
                d.buf.insert(t, false);
                d.ed.reveal = true;
                d.ed.want_focus = true;
            }
            d.edited = Instant::now();
        }
    }
    pub fn insert_image_bytes(&mut self, b: &[u8]) {
        // dokumen baru: minta simpan dulu
        if self.docs.get(self.active).map(|d| d.path.is_none()).unwrap_or(false) && !self.save_at(self.active, true) {
            self.say(tr("Save the document first so images can go into the assets folder"));
            return;
        }
        match self.doc_assets() {
            Ok((root, dir, stem)) => match assets::Assets::new(&root, &dir, &stem).add(b, "png") {
                Ok(u) => {
                    self.insert_text(&format!("![]({u})"));
                    self.asset_list.0 = None;
                    self.say(trf("Image saved: {0}", &[&u]));
                }
                Err(e) => self.say(trf("Could not save the image: {0}", &[&e])),
            },
            Err(e) => self.say(e),
        }
    }
    pub fn insert_image_file(&mut self, p: &Path) {
        if self.docs.get(self.active).map(|d| d.path.is_none()).unwrap_or(false) && !self.save_at(self.active, true) {
            return;
        }
        match self.doc_assets() {
            Ok((root, dir, _)) => match assets::import_file(p, &root, &dir) {
                Ok(u) => {
                    let alt = p.file_stem().unwrap_or_default().to_string_lossy().replace(['[', ']'], "");
                    self.insert_text(&format!("![{alt}]({u})"));
                    self.asset_list.0 = None;
                }
                Err(e) => self.say(trf("Could not copy the image: {0}", &[&e])),
            },
            Err(e) => self.say(e),
        }
    }
    /// data: URI dan gambar lokal di luar proyek dipindah ke assets.
    fn collect(&mut self) {
        let (root, dir, stem) = match self.doc_assets() {
            Ok(x) => x,
            Err(e) => return self.say(e),
        };
        let text = self.docs[self.active].buf.text();
        let mut a = assets::Assets::new(&root, &dir, &stem);
        let mut out = text.clone();
        let (mut n, mut fail, mut remote) = (0, 0, 0);
        let mut seen = std::collections::HashSet::new();
        for (u, _) in assets::links_in(&text) {
            if !seen.insert(u.clone()) {
                continue;
            }
            let new = if u.starts_with("data:image") {
                images::data_uri(&u).and_then(|b| a.add(&b, "png").ok())
            } else if let Some(local) = u.strip_prefix(if cfg!(windows) { "file:///" } else { "file://" }).map(|p| PathBuf::from(assets::url_decode(p))).or_else(|| {
                let q = PathBuf::from(assets::url_decode(&u));
                (q.is_absolute() && (!cfg!(windows) || !u.starts_with('/')) && q.is_file()).then_some(q)
            }) {
                if !assets::is_image(&local) {
                    continue;
                }
                std::fs::read(&local).ok().and_then(|b| a.add(&b, "png").ok())
            } else {
                if u.starts_with("http") && assets::is_image(Path::new(u.split('?').next().unwrap_or(""))) {
                    remote += 1;
                }
                // gambar relatif yang berada di luar folder proyek
                match assets::resolve(&u, &dir, &root) {
                    Some(p) if assets::is_image(&p) && !p.starts_with(&root) && p.exists() => std::fs::read(&p).ok().and_then(|b| a.add(&b, "png").ok()),
                    _ => continue,
                }
            };
            match new {
                Some(v) => {
                    out = out.replace(&u, &v);
                    n += 1;
                }
                None => fail += 1,
            }
        }
        if n > 0 {
            self.docs[self.active].buf.set_text(&out);
            self.asset_list.0 = None;
        }
        let mut m = trf("{0} images moved into assets", &[&n]);
        if fail > 0 {
            m += &trf(", {0} unreadable", &[&fail]);
        }
        if remote > 0 {
            m += &trf(", {0} online images left alone (offline mode)", &[&remote]);
        }
        self.say(m);
    }

    pub fn convert_dialog(&mut self, files: Vec<PathBuf>) {
        let files: Vec<PathBuf> = files.into_iter().filter(|f| convert::find(f).is_some()).collect();
        let (root, out) = match (self.ws(), files.first().and_then(|f| f.parent())) {
            (Some(w), _) => {
                let d = w.join("docs");
                (w.clone(), if d.is_dir() { d } else { w })
            }
            (None, Some(p)) => (p.to_path_buf(), p.to_path_buf()),
            _ => (PathBuf::new(), PathBuf::new()),
        };
        self.modal = Some(Modal::Convert(ConvertDlg { files, out, root, pages: String::new(), password: String::new(), opt: Default::default(), open_after: true, err: String::new() }));
    }
    pub fn start_convert(&mut self, d: &ConvertDlg, ctx: &egui::Context) -> Result<(), String> {
        if d.files.is_empty() {
            return Err(tr("choose a PDF file").into());
        }
        if d.out.as_os_str().is_empty() {
            return Err(tr("choose a target folder").into());
        }
        let mut opt = d.opt.clone();
        opt.pages = aim_core::pdf::parse_pages(&d.pages)?;
        opt.password = (!d.password.is_empty()).then(|| d.password.clone());
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (files, c2, ctx2) = (d.files.clone(), cancel.clone(), ctx.clone());
        // assets di akar proyek bila tujuan ada di dalamnya, jika tidak di folder tujuan
        let root = if d.out.starts_with(&d.root) && !d.root.as_os_str().is_empty() { d.root.clone() } else { d.out.clone() };
        let out = d.out.clone();
        std::thread::spawn(move || {
            for (i, f) in files.iter().enumerate() {
                if c2.load(Ordering::Relaxed) {
                    break;
                }
                let job = convert::Job { input: f.clone(), out_dir: out.clone(), root: root.clone(), pdf: opt.clone() };
                let mut prog = |k, n| {
                    let _ = tx.send(ConvMsg::Progress(i, k, n));
                    ctx2.request_repaint();
                    !c2.load(Ordering::Relaxed)
                };
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| convert::run(&job, &mut prog))).unwrap_or_else(|_| Err(tr("the PDF is damaged or unsupported").into()));
                let _ = tx.send(ConvMsg::File(i, r));
                ctx2.request_repaint();
            }
            let _ = tx.send(ConvMsg::End);
            ctx2.request_repaint();
        });
        self.conv = Some(ConvRun { results: d.files.iter().map(|_| None).collect(), files: d.files.clone(), cur: (0, 0, 0), cancel, rx, done: false, open_after: d.open_after });
        Ok(())
    }
    fn poll_convert(&mut self) {
        let mut opens = Vec::new();
        let mut msg = None;
        if let Some(c) = &mut self.conv {
            while let Ok(m) = c.rx.try_recv() {
                match m {
                    ConvMsg::Progress(a, b, n) => c.cur = (a, b, n),
                    ConvMsg::File(i, r) => {
                        if let (Ok(d), true) = (&r, c.open_after) {
                            opens.push(d.md.clone());
                        }
                        c.results[i] = Some(r);
                    }
                    ConvMsg::End => {
                        c.done = true;
                        let ok = c.results.iter().filter(|r| matches!(r, Some(Ok(_)))).count();
                        msg = Some(trf("Conversion finished: {0} of {1} files", &[&ok, &c.files.len()]));
                    }
                }
            }
        }
        for p in opens {
            self.open(&p);
            self.tree.refresh();
            self.asset_list.0 = None;
        }
        if let Some(m) = msg {
            self.say(m);
        }
    }

    // ---------------- perintah

    pub fn run(&mut self, c: Cmd, ctx: &egui::Context) {
        use Cmd::*;
        let text = self.doc().map(|d| !d.is_md()).unwrap_or(false);
        let c = match c {
            Bold if text => Cmd::Op(self::Op::Brace),
            Italic if text => Cmd::Op(self::Op::SplitL),
            c => c,
        };
        let edit = |a: &mut App, f: &mut dyn FnMut(&mut Doc)| {
            if let Some(d) = a.doc() {
                if d.mode == store::Mode::Read {
                    return;
                }
                if d.mode == store::Mode::Editor && d.live.is_none() {
                    if !d.rich.active() {
                        let e = d.buf.text().trim_end().len();
                        d.rich_virt(e, "");
                    }
                    d.rich_block(f);
                    d.rich.focus = true;
                    return;
                }
                // mode langsung: jalankan pada blok aktif sebagai penyangga mini
                if let Some(l) = &mut d.live {
                    live_mini(ctx, l, live_id(d.uid, l.seq), f);
                    d.live_apply();
                    return;
                }
                f(d);
                d.edited = Instant::now();
                d.ed.reveal = true;
                d.ed.want_focus = true;
            }
        };
        // gaya sebaris pada mode Editor
        if let Some(d) = self.doc().filter(|d| d.mode == store::Mode::Editor && d.live.is_none() && d.is_md()) {
            let bit = match c {
                Bold => Some(crate::md::BOLD),
                Italic => Some(crate::md::ITALIC),
                Strike => Some(crate::md::STRIKE),
                Code => Some(crate::md::CODE),
                _ => None,
            };
            if let Some(b) = bit {
                d.rich_style(b);
                d.rich.focus = true;
                return;
            }
            match c {
                Link => {
                    let cur = d.rich_link_at().unwrap_or_default();
                    if !d.rich.empty_sel() {
                        self.modal = Some(Modal::Link(cur));
                    } else {
                        self.say(tr("Select the text for the link first"));
                    }
                    return;
                }
                Undo | Redo => {
                    d.rich_undo(c == Undo);
                    return;
                }
                Cut | Copy => {
                    let t = d.rich_copy();
                    if !t.is_empty() {
                        ctx.copy_text(t);
                        if c == Cut {
                            d.rich_delete_sel();
                        }
                    }
                    d.rich.focus = true;
                    return;
                }
                TableOp(n) => {
                    if !d.rich_table(n) {
                        self.say(tr("Place the cursor inside a table"));
                    }
                    return;
                }
                _ => {}
            }
        }
        match c {
            TableOp(_) => self.say(tr("Place the cursor inside a table")),
            Cmd::Op(o) => self.run_op(o, ctx),
            Full => {
                self.full = !self.full;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full));
            }
            OnTop => {
                self.on_top = !self.on_top;
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
            }
            Guides => self.st.guides = !self.st.guides,
            FindNext => self.find_step(false),
            FindPrev => self.find_step(true),
            New => self.new_doc(),
            Open => {
                let mut d = rfd::FileDialog::new().add_filter(tr("Markdown & text"), &["md", "markdown", "mdown", "txt", "pdf"]).add_filter(tr("All"), &["*"]);
                if let Some(x) = self.docs.get(self.active).and_then(|d| d.path.as_ref()).and_then(|p| p.parent()) {
                    d = d.set_directory(x);
                }
                for p in d.pick_files().unwrap_or_default() {
                    self.open(&p);
                }
            }
            OpenDir => {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.open_dir(&p);
                }
            }
            Save | SaveAs => {
                if !self.home_active {
                    self.save_at(self.active, c == SaveAs);
                }
            }
            SaveAll => {
                for i in 0..self.docs.len() {
                    if self.docs[i].buf.dirty() && !self.save_at(i, false) {
                        break;
                    }
                }
            }
            Close => {
                if self.home_active {
                    if !self.docs.is_empty() {
                        self.home_active = false;
                    }
                } else {
                    self.close_at(self.active, false)
                }
            }
            CloseAll => {
                for i in (0..self.docs.len()).rev() {
                    if !self.docs[i].buf.dirty() || self.docs[i].buf.len_bytes() == 0 {
                        self.close_at(i, true);
                    }
                }
                if let Some(i) = self.docs.iter().position(|d| d.buf.dirty()) {
                    self.close_at(i, false);
                }
            }
            Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Undo | Redo => {
                if let Some(d) = self.doc() {
                    d.undo_redo(c == Undo);
                    d.ed.reveal = true;
                    d.edited = Instant::now();
                }
            }
            Cut | Copy => {
                if let Some(d) = self.doc() {
                    if !d.buf.sel.is_empty() {
                        ctx.copy_text(d.buf.selected());
                        if c == Cut {
                            d.buf.insert("", false);
                        }
                    }
                }
            }
            Paste => {
                let t = arboard::Clipboard::new().ok().and_then(|mut k| match k.get_text() {
                    Ok(t) if !t.is_empty() => Some(Ok(t)),
                    _ => k.get_image().ok().map(Err),
                });
                match t {
                    Some(Ok(t)) => self.insert_text(&t.replace("\r\n", "\n")),
                    Some(Err(i)) => {
                        let im = egui::ColorImage::from_rgba_unmultiplied([i.width, i.height], &i.bytes);
                        if let Some(b) = images::to_png(&im) {
                            self.insert_image_bytes(&b);
                        }
                    }
                    None => {}
                }
            }
            Find | Replace => {
                self.find.open = true;
                self.find.replace = c == Replace;
                self.find.focus = true;
                let s = self.doc().map(|d| d.buf.selected()).unwrap_or_default();
                if !s.is_empty() && !s.contains('\n') {
                    self.find.q = s;
                }
                if let Some(d) = self.doc() {
                    if matches!(d.mode, store::Mode::Read | store::Mode::Live | store::Mode::Editor) {
                        d.mode = store::Mode::Split;
                        d.live = None;
                    }
                }
            }
            FindFiles => {
                self.st.sidebar = true;
                self.st.side_tab = 2;
                self.search.focus = true;
                let s = self.doc().map(|d| d.buf.selected()).unwrap_or_default();
                if !s.is_empty() && !s.contains('\n') {
                    self.search.q = s;
                }
            }
            Goto => self.modal = Some(Modal::Goto(String::new())),
            Palette => self.modal = Some(Modal::Palette(String::new(), 0)),
            Bold => edit(self, &mut |d| ops::toggle_wrap(&mut d.buf, "**", "**")),
            Italic => edit(self, &mut |d| ops::toggle_wrap(&mut d.buf, "*", "*")),
            Strike => edit(self, &mut |d| ops::toggle_wrap(&mut d.buf, "~~", "~~")),
            Code => edit(self, &mut |d| ops::toggle_wrap(&mut d.buf, "`", "`")),
            Link => edit(self, &mut |d| {
                let t = d.buf.selected();
                let (a, _) = d.buf.sel.range();
                let url = t.starts_with("http");
                let s = if url { format!("[]({t})") } else { format!("[{t}](url)") };
                d.buf.insert(&s, false);
                if !t.contains('\n') {
                    d.buf.sel = if url { Sel::at(Pos::new(a.line, a.col + 1)) } else { Sel { anchor: Pos::new(a.line, a.col + t.len() + 3), cur: Pos::new(a.line, a.col + t.len() + 6) } };
                }
            }),
            Image => {
                if let Some(v) = rfd::FileDialog::new().add_filter(tr("Image"), assets::IMG_EXT).pick_files() {
                    for p in v {
                        self.insert_image_file(&p);
                    }
                }
            }
            H(n) => edit(self, &mut |d| ops::toggle_mark(&mut d.buf, ops::Mark::Heading(n))),
            Bullet => edit(self, &mut |d| ops::toggle_mark(&mut d.buf, ops::Mark::Bullet)),
            Number => edit(self, &mut |d| ops::toggle_mark(&mut d.buf, ops::Mark::Number)),
            Task => edit(self, &mut |d| ops::toggle_mark(&mut d.buf, ops::Mark::Task)),
            Quote => edit(self, &mut |d| ops::toggle_mark(&mut d.buf, ops::Mark::Quote)),
            CodeBlock => edit(self, &mut |d| {
                let t = d.buf.selected();
                ops::insert_block(&mut d.buf, &if t.is_empty() { "```\n\u{1}\n```".to_string() } else { format!("```\u{1}\n{t}\n```") })
            }),
            Table => self.modal = Some(Modal::Table(3, 3)),
            FormatTable => {
                let mut ok = false;
                edit(self, &mut |d| ok = ops::format_table(&mut d.buf));
                if !ok {
                    self.say(tr("Place the cursor inside a table"));
                }
            }
            Rule => edit(self, &mut |d| ops::insert_block(&mut d.buf, "---")),
            Alert(n) => edit(self, &mut |d| {
                let t = d.buf.selected();
                let body = t.lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n");
                let k = ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"][n];
                ops::insert_block(&mut d.buf, &format!("> [!{k}]\n{}\u{1}", if body.is_empty() { "> ".into() } else { body }))
            }),
            Details => edit(self, &mut |d| {
                let t = d.buf.selected();
                ops::insert_block(&mut d.buf, &format!("<details>\n<summary>\u{1}Ringkasan</summary>\n\n{t}\n\n</details>"))
            }),
            Math => edit(self, &mut |d| {
                let t = d.buf.selected();
                if t.is_empty() { ops::insert_block(&mut d.buf, "$$\n\u{1}\n$$") } else { ops::toggle_wrap(&mut d.buf, "$", "$") }
            }),
            Toc => {
                if let Some(d) = self.doc() {
                    d.live = None;
                    let t = d.buf.text();
                    match repo::update_toc(&t) {
                        Some(n) => d.buf.set_text(&n),
                        None => ops::insert_block(&mut d.buf, repo::toc_block(&t).trim_end()),
                    }
                    d.edited = Instant::now();
                }
            }
            Mode(m) => {
                if let Some(d) = self.doc() {
                    d.mode = m;
                    d.live = None;
                    d.rich.clear();
                    d.ed.reveal = true;
                    d.sync = -1.0;
                    if m != store::Mode::Read {
                        d.ed.want_focus = true;
                    }
                }
            }
            Sidebar => self.st.sidebar = !self.st.sidebar,
            Wrap => self.st.wrap = !self.st.wrap,
            Numbers => self.st.numbers = !self.st.numbers,
            Whitespace => self.st.whitespace = !self.st.whitespace,
            Dark => self.st.dark = !self.st.dark,
            Autosave => self.st.autosave = !self.st.autosave,
            ZoomIn => self.st.size = (self.st.size + 1.0).min(40.0),
            ZoomOut => self.st.size = (self.st.size - 1.0).max(8.0),
            Zoom0 => self.st.size = 14.0,
            Convert => {
                let v = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files().unwrap_or_default();
                if !v.is_empty() {
                    self.convert_dialog(v);
                }
            }
            Scaffold => {
                if let Some(p) = rfd::FileDialog::new().set_title(tr("Choose project folder")).pick_folder() {
                    let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(tr("Project").into());
                    self.modal = Some(Modal::Scaffold(p, n));
                }
            }
            Check => {
                let root = self.ws().or_else(|| self.docs.get(self.active).filter(|d| d.path.is_some()).map(|d| d.root(None)));
                match root {
                    Some(r) => {
                        let rep = assets::check(&r);
                        self.say(trf("{0} broken links, {1} unused assets", &[&rep.broken.len(), &rep.unused.len()]));
                        self.report = Some((r, rep));
                        self.st.sidebar = true;
                        self.st.side_tab = 3;
                    }
                    None => self.say(tr("Open a folder or save the document first")),
                }
            }
            Collect => self.collect(),
            Repo => {
                let dir = self.ws().or_else(|| self.doc().and_then(|d| d.path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf()))));
                match dir {
                    Some(d) => {
                        if self.home.is_none() {
                            self.set_home(&d);
                        }
                        self.home_active = true;
                    }
                    None => self.say(tr("Open a folder first (Ctrl+Shift+O)")),
                }
            }
            About => self.modal = Some(Modal::About),
            Prefs => {
                self.langs = aim_core::i18n::list(&aim_core::i18n::dirs(&store::dir()));
                self.modal = Some(Modal::Prefs);
            }
            Assoc => {
                self.assoc.at = None;
                self.modal = Some(Modal::Assoc);
            }
            NextTab | PrevTab => {
                if !self.docs.is_empty() {
                    let n = self.docs.len();
                    if self.home_active {
                        self.home_active = false;
                    } else {
                        self.active = (self.active + if c == NextTab { 1 } else { n - 1 }) % n;
                    }
                }
            }
        }
    }

    pub fn follow(&mut self, url: &str, from_home: bool, ctx: &egui::Context) {
        if let Some(a) = url.strip_prefix('#') {
            if from_home {
                if let Some(h) = &mut self.home {
                    h.view.jump = h.view.anchor(a);
                }
            } else if let Some(d) = self.docs.get_mut(self.active) {
                d.view.jump = d.view.anchor(a);
                if d.mode == Mode::Split {
                    d.sync = -2.0;
                }
            }
            return;
        }
        if assets::is_remote(url) {
            let ok = ["http://", "https://", "mailto:"].iter().any(|p| url.to_lowercase().starts_with(p));
            if ok {
                // dibuka di browser bawaan hanya atas klik pengguna
                ctx.open_url(egui::OpenUrl::new_tab(url));
            } else {
                self.say(trf("Unsupported link scheme: {0}", &[&url]));
            }
            return;
        }
        let ws = self.ws();
        let (dir, root) = if from_home {
            let h = self.home.as_ref().unwrap();
            (h.readme.as_ref().and_then(|r| r.parent().map(|p| p.to_path_buf())).unwrap_or(h.dir.clone()), ws.unwrap_or(h.dir.clone()))
        } else {
            let d = &self.docs[self.active];
            (d.dir(ws.as_deref()), d.root(ws.as_deref()))
        };
        let Some(p) = assets::resolve(url, &dir, &root) else { return };
        let anchor = url.split_once('#').map(|x| x.1.to_string());
        if p.is_dir() {
            self.set_home(&p);
            self.home_active = true;
        } else if p.is_file() {
            // hanya buka yang dikenal; berkas lain ditunjukkan di Explorer, tidak dijalankan
            let known = assets::is_markdown(&p) || convert::find(&p).is_some() || assets::is_image(&p) || Doc::open(0, &p, Mode::Source).is_ok();
            if !known {
                panels::reveal(&p);
            } else if self.open(&p) && assets::is_markdown(&p) {
                let i = self.active;
                let d = &mut self.docs[i];
                if d.mode == Mode::Source {
                    d.mode = Mode::Read;
                }
                d.refresh_view();
                if let Some(a) = anchor {
                    d.view.jump = d.view.anchor(&a);
                }
            }
        } else {
            self.say(trf("Not found: {0}", &[&p.display()]));
        }
    }

    pub fn act(&mut self, a: Act, from_home: bool, ctx: &egui::Context) {
        match a {
            Act::Link(u) => self.follow(&u, from_home, ctx),
            Act::Toggle(usize::MAX) => {}
            Act::Toggle(off) if !from_home => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    if d.view.rev != d.buf.rev {
                        return;
                    }
                    let p = d.buf.pos_of(off);
                    let l = &d.buf.lines[p.line];
                    if l[p.col..].starts_with('[') && l.len() > p.col + 2 {
                        let on = !l[p.col..].starts_with("[ ]");
                        let keep = d.buf.sel;
                        d.buf.begin();
                        d.buf.replace(Pos::new(p.line, p.col + 1), Pos::new(p.line, p.col + 2), if on { " " } else { "x" });
                        d.buf.sel = keep;
                        d.buf.commit(false);
                        d.edited = Instant::now();
                    }
                }
            }
            Act::Object(i) => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.rich.clear();
                    d.rich.object = Some(i);
                    d.rich.focus = true;
                    d.rich.rev = d.buf.rev;
                }
            }
            Act::Edit(usize::MAX, _) if self.docs.get(self.active).map(|d| d.mode == Mode::Editor).unwrap_or(false) => {
                let d = &mut self.docs[self.active];
                d.live = None;
                let e = d.buf.text().trim_end().len();
                d.rich_virt(e, "");
            }
            Act::Edit(i, at) => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    if d.view.rev == d.buf.rev {
                        d.rich.clear();
                        d.live_block(i, at);
                    }
                }
            }
            Act::Source(off) if !from_home => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    let p = d.buf.pos_of(off);
                    if d.mode == Mode::Read {
                        d.mode = Mode::Split;
                    }
                    let Doc { ed, buf, .. } = d;
                    ed.goto(buf, p);
                }
            }
            _ => {}
        }
    }

    // ---------------- sesi

    fn session(&mut self, all: bool) {
        if self.inst.is_none() {
            return;
        }
        // cadangkan dokumen yang belum disimpan, seperti snapshot Notepad++
        let bd = store::backup_dir();
        let mut saved = Vec::new();
        for d in &mut self.docs {
            let dirty = d.buf.dirty() && d.buf.len_bytes() + d.path.iter().count() > 0;
            let name = format!("{}.txt", d.uid);
            if dirty && (d.backed != d.buf.rev || all) {
                let _ = std::fs::create_dir_all(&bd);
                // UTF-8 + LF; hanya dipakai internal
                if aim_core::textfile::write_atomic(&bd.join(&name), d.buf.text().as_bytes()).is_ok() {
                    d.backed = d.buf.rev;
                }
            } else if !dirty && d.backed != 0 {
                let _ = std::fs::remove_file(bd.join(&name));
                d.backed = 0;
            }
            saved.push(Saved { path: d.path.clone(), name: d.name.clone(), mode: d.mode, line: d.buf.sel.cur.line, backup: dirty.then_some(name) });
        }
        if all {
            let keep: Vec<String> = saved.iter().filter_map(|s: &Saved| s.backup.clone()).collect();
            for e in std::fs::read_dir(&bd).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.ends_with(".txt") && !keep.contains(&n) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        self.st.docs = saved;
        self.st.active = self.active;
        self.st.win = self.win.or(self.st.win);
        let sig = assets::hash(&serde_json::to_vec(&self.st).unwrap_or_default());
        if sig != self.last_sig || all {
            self.last_sig = sig;
            store::save(&self.st);
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        self.images.poll(ctx);
        self.poll_convert();
        let got: Vec<PathBuf> = self.opens.iter().chain(&self.finder).flat_map(|r| r.try_iter().flatten().collect::<Vec<_>>()).collect();
        if !got.is_empty() {
            for p in &got {
                self.open(p);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if let Some(rx) = &self.search.rx {
            let mut done = false;
            loop {
                match rx.try_recv() {
                    Ok(r) => self.search.results.push(r),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        done = true;
                        break;
                    }
                    Err(_) => break,
                }
            }
            if done {
                self.search.rx = None;
            }
        }
        let focused = ctx.input(|i| i.focused);
        if focused && self.last_poll.elapsed() > Duration::from_millis(1500) {
            self.last_poll = Instant::now();
            for i in 0..self.docs.len() {
                if self.docs[i].check_disk() {
                    let n = self.docs[i].name.clone();
                    self.say(trf("{0} changed on disk and was reloaded", &[&n]));
                }
            }
        }
        if self.st.autosave {
            for d in &mut self.docs {
                if d.path.is_some() && d.buf.dirty() && !d.conflict && !d.missing && d.edited.elapsed() > Duration::from_secs(2) {
                    let _ = d.save();
                }
            }
        }
        if self.last_session.elapsed() > Duration::from_secs(7) {
            self.last_session = Instant::now();
            self.session(false);
        }
        // sekali bangun per beberapa detik; selain itu tidak menggambar saat diam
        ctx.request_repaint_after(Duration::from_secs(3));
    }

    fn update_find(&mut self) {
        let Some(d) = self.docs.get_mut(self.active) else { return };
        if !self.find.open || self.home_active {
            d.ed.hits.clear();
            return;
        }
        let sig = format!("{}|{}{}{}{}", self.find.q, self.find.case, self.find.word, self.find.regex, self.find.ext);
        if self.find.key != (d.uid, d.buf.rev, sig.clone()) {
            self.find.key = (d.uid, d.buf.rev, sig);
            self.find.hits.clear();
            self.find.err.clear();
            if !self.find.q.is_empty() {
                match self.find.build() {
                    Ok(re) => {
                        let t = d.buf.text();
                        let (mut line, mut start) = (0usize, 0usize);
                        let mut at = |off: usize| -> Pos {
                            // offset selalu naik: cukup maju
                            while line + 1 < d.buf.lines.len() && off > start + d.buf.lines[line].len() {
                                start += d.buf.lines[line].len() + 1;
                                line += 1;
                            }
                            Pos::new(line, off - start)
                        };
                        for m in re.find_iter(&t).filter(|m| !m.is_empty()).take(50_000) {
                            let a = at(m.start());
                            let b = at(m.end());
                            self.find.hits.push((a, b));
                        }
                    }
                    Err(e) => self.find.err = e,
                }
            }
            d.ed.hits = self.find.hits.clone();
        } else if d.ed.hits.len() != self.find.hits.len() {
            d.ed.hits = self.find.hits.clone();
        }
    }
    pub fn find_step(&mut self, back: bool) {
        self.update_find();
        let Some(d) = self.docs.get_mut(self.active) else { return };
        let h = &self.find.hits;
        if h.is_empty() {
            return;
        }
        let (a, b) = d.buf.sel.range();
        let i = if back { h.iter().rposition(|x| x.0 < a).unwrap_or(h.len() - 1) } else { h.iter().position(|x| x.0 >= b && !(x.0 == a && x.1 == b)).unwrap_or(0) };
        d.buf.sel = Sel { anchor: h[i].0, cur: h[i].1 };
        d.ed.reveal = true;
        d.ed.center = true;
    }
    pub fn replace_one(&mut self) {
        self.update_find();
        let Ok(re) = self.find.build() else { return };
        let with = if self.find.ext && !self.find.regex { unescape(&self.find.with) } else { self.find.with.clone() };
        let rx = self.find.regex;
        if let Some(d) = self.docs.get_mut(self.active) {
            let (a, b) = d.buf.sel.range();
            if self.find.hits.iter().any(|h| *h == (a, b)) {
                let s = d.buf.selected();
                let n = if rx { re.replace(&s, with.as_str()).into_owned() } else { with };
                d.buf.insert(&n, false);
                d.edited = Instant::now();
            }
        }
        self.find_step(false);
    }
    pub fn replace_all(&mut self) {
        self.update_find();
        let n = self.find.hits.len();
        let Ok(re) = self.find.build() else { return };
        if n == 0 {
            return;
        }
        let with = if self.find.ext && !self.find.regex { unescape(&self.find.with) } else { self.find.with.clone() };
        let rx = self.find.regex;
        if let Some(d) = self.docs.get_mut(self.active) {
            let t = d.buf.text();
            let r = if rx { re.replace_all(&t, with.as_str()) } else { re.replace_all(&t, regex::NoExpand(&with)) };
            d.buf.set_text(&r);
            d.edited = Instant::now();
        }
        self.say(trf("{0} replaced", &[&n]));
    }
}

pub fn live_id(uid: u64, seq: u64) -> Id {
    Id::unique(("live", uid, seq))
}

/// Jalankan operasi Buffer pada teks blok langsung, kursor ikut terbawa.
fn live_mini(ctx: &egui::Context, l: &mut Live, id: Id, f: &mut dyn FnMut(&mut Doc)) {
    use egui::text::{CCursor, CCursorRange};
    let mut mini = Doc::new(0, "", &l.text, Mode::Source);
    if let Some(r) = egui::TextEdit::load_state(ctx, id).and_then(|s| s.cursor.char_range()) {
        let by = |n: usize| l.text.char_indices().nth(n).map(|x| x.0).unwrap_or(l.text.len());
        let (a, b) = (by(r.secondary.index.0), by(r.primary.index.0));
        mini.buf.sel = Sel { anchor: mini.buf.pos_of(a), cur: mini.buf.pos_of(b) };
    }
    f(&mut mini);
    l.text = mini.buf.text();
    let ch = |p: Pos| l.text[..mini.buf.byte_offset(p)].chars().count();
    let mut s = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    s.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(ch(mini.buf.sel.anchor)), CCursor::new(ch(mini.buf.sel.cur)))));
    s.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _f: &mut eframe::Frame) {
        #[cfg(any(debug_assertions, feature = "drive"))]
        if let (Some(d), Some(c)) = (&mut self.drive, _f.info().cpu_usage) {
            d.cpu.push(c);
        }
        let ctx = ui.ctx().clone();
        if self.theme_set != Some(self.st.dark) {
            self.theme_set = Some(self.st.dark);
            theme::apply(&ctx, self.st.dark);
            self.frames = 0;
        }
        // winit dapat menimpa atribut bilah judul sesaat setelah jendela muncul
        if self.frames < 3 {
            self.frames += 1;
            let p = theme::pal(self.st.dark);
            if let Some(h) = self.hwnd {
                crate::titlebar::apply(h, self.st.dark, p.bg, p.fg);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if self.st.dark { egui::SystemTheme::Dark } else { egui::SystemTheme::Light }));
            ctx.request_repaint();
        }
        self.poll(&ctx);
        self.win = ctx.input(|i| i.viewport().inner_rect.filter(|_| i.viewport().maximized != Some(true)).map(|r| [r.width(), r.height()])).filter(|w| w[0] > 300.0).or(self.win);

        // pintasan
        if self.modal.is_none() {
            let mut hit = Vec::new();
            ctx.input_mut(|i| {
                let mut list: Vec<_> = commands().into_iter().filter_map(|(c, _, s)| s.map(|s| (c, s))).collect();
                list.sort_by_key(|(_, s)| std::cmp::Reverse(s.modifiers.ctrl as u8 + s.modifiers.command as u8 + s.modifiers.shift as u8 + s.modifiers.alt as u8));
                for (c, s) in list {
                    if i.consume_shortcut(&s) {
                        hit.push(c);
                    }
                }
                if i.consume_key(Modifiers::COMMAND, Key::Plus) {
                    hit.push(Cmd::ZoomIn);
                }
            });
            for c in hit {
                self.run(c, &ctx);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F3)) {
                self.find_step(false);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F3)) {
                self.find_step(true);
            }
        }
        let z = ctx.input(|i| if i.modifiers.command { i.zoom_delta() } else { 1.0 });
        if z != 1.0 {
            self.st.size = (self.st.size * z).clamp(8.0, 40.0);
        }
        // seret & lepas
        let drops: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !drops.is_empty() {
            let (pdf, rest): (Vec<_>, Vec<_>) = drops.into_iter().filter(|p| !p.as_os_str().is_empty()).partition(|p| convert::find(p).is_some());
            for p in rest {
                if assets::is_image(&p) && !self.home_active && self.doc().map(|d| d.is_md()).unwrap_or(false) {
                    self.insert_image_file(&p);
                } else {
                    self.open(&p);
                }
            }
            if !pdf.is_empty() {
                self.convert_dialog(pdf);
            }
        }
        self.update_find();

        panels::menu(self, ui);
        panels::toolbar(self, ui);
        panels::status(self, ui);
        panels::strip(self, ui);
        if self.st.sidebar {
            panels::sidebar(self, ui);
        }
        panels::tabs(self, ui);
        if self.find.open && !self.home_active {
            panels::findbar(self, ui);
        }
        panels::notice(self, ui);
        egui::CentralPanel::no_frame().show(ui, |ui| {
            if self.home_active && self.home.is_some() {
                panels::home(self, ui);
            } else {
                self.center(ui);
            }
        });
        dialogs::convert_window(self, &ctx);
        dialogs::modal(self, &ctx);

        let t = if self.home_active {
            format!("{} - AllInMarkdown", self.home.as_ref().map(|h| h.dir.display().to_string()).unwrap_or_default())
        } else {
            self.docs.get(self.active).map(|d| format!("{}{} - AllInMarkdown", if d.buf.dirty() { "*" } else { "" }, d.path.as_ref().map(|p| p.display().to_string()).unwrap_or(d.name.clone()))).unwrap_or("AllInMarkdown".into())
        };
        if t != self.title {
            self.title = t.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t));
        }
        // tanpa kunci sesi tidak ada cadangan: jangan tutup dengan perubahan belum disimpan
        if self.inst.is_none() && ctx.input(|i| i.viewport().close_requested()) {
            if let Some(i) = self.docs.iter().position(|d| d.buf.dirty() && d.buf.len_bytes() > 0) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.close_at(i, false);
                return;
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            self.closing = true;
            self.session(true);
        }
    }
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        theme::pal(self.st.dark).bg.to_normalized_gamma_f32()
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.session(true);
    }
    #[cfg(any(debug_assertions, feature = "drive"))]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(d) = &mut self.drive {
            d.hook(ctx, raw);
        }
    }
    fn persist_egui_memory(&self) -> bool {
        false
    }
}

/// Tanggal dan waktu setempat.
fn now(long: bool) -> String {
    let [y, mo, dow, d, h, mi] = aim_core::platform::local_time();
    if long {
        let days = [tr("Sunday"), tr("Monday"), tr("Tuesday"), tr("Wednesday"), tr("Thursday"), tr("Friday"), tr("Saturday")];
        let months = [tr("January"), tr("February"), tr("March"), tr("April"), tr("May"), tr("June"), tr("July"), tr("August"), tr("September"), tr("October"), tr("November"), tr("December")];
        format!("{}, {d} {} {y} {h:02}:{mi:02}", days[dow as usize % 7], months[(mo as usize + 11) % 12])
    } else {
        format!("{y}-{mo:02}-{d:02} {h:02}:{mi:02}")
    }
}

impl App {
    fn run_op(&mut self, o: Op, ctx: &egui::Context) {
        let Some(d) = self.docs.get_mut(self.active).filter(|_| !self.home_active) else { return };
        match o {
            Op::CopyPath | Op::CopyName | Op::CopyDir => {
                let p = d.path.clone();
                let t = match o {
                    Op::CopyName => d.name.clone(),
                    Op::CopyPath => p.map(|p| p.display().to_string()).unwrap_or_default(),
                    _ => p.and_then(|p| p.parent().map(|p| p.display().to_string())).unwrap_or_default(),
                };
                return ctx.copy_text(t);
            }
            Op::ReadOnly => {
                d.read_only = !d.read_only;
                return;
            }
            Op::Mark | Op::MarkNext | Op::MarkPrev | Op::MarkClear => {
                let l = d.buf.sel.cur.line;
                let b = &mut d.buf;
                let to = match o {
                    Op::Mark => {
                        if !b.marks.remove(&l) {
                            b.marks.insert(l);
                        }
                        None
                    }
                    Op::MarkClear => {
                        b.marks.clear();
                        None
                    }
                    Op::MarkNext => b.marks.range(l + 1..).next().or(b.marks.iter().next()).copied(),
                    _ => b.marks.range(..l).next_back().or(b.marks.iter().next_back()).copied(),
                };
                if let Some(t) = to {
                    self.jump_line(t);
                }
                return;
            }
            Op::FindSel => {
                let t = if d.buf.sel.is_empty() {
                    let (a, e) = d.buf.word_at(d.buf.sel.cur);
                    d.buf.sel = Sel { anchor: a, cur: e };
                    d.buf.selected()
                } else {
                    d.buf.selected()
                };
                if !t.is_empty() && !t.contains('\n') {
                    self.find.q = t;
                    self.find.open = true;
                    self.find.regex = false;
                    self.find_step(false);
                }
                return;
            }
            Op::SelectAll if d.mode != Mode::Editor => {
                d.buf.multi.clear();
                d.buf.sel = Sel { anchor: Pos::default(), cur: d.buf.end() };
                d.ed.want_focus = true;
                return;
            }
            Op::Brace | Op::SelNext | Op::SelAll | Op::Complete | Op::SelectAll => {
                match o {
                    Op::Brace => {
                        if let Some((a, z)) = ops::brace(&d.buf) {
                            d.buf.multi.clear();
                            let at_open = d.buf.sel.cur == a;
                            d.buf.sel = Sel::at(if at_open { z } else if d.buf.sel.cur == z { a } else { z });
                        }
                    }
                    Op::SelNext => {
                        d.buf.select_next();
                    }
                    Op::SelAll => {
                        let n = d.buf.select_all_same();
                        d.ed.want_focus = true;
                        return self.say(trf("{0} occurrences selected", &[&n]));
                    }
                    Op::Complete => d.ed.comp = ops::completions(&d.buf).map(|(p, v)| (p, v, 0)),
                    _ => {}
                }
                d.ed.reveal = true;
                d.ed.want_focus = true;
                return;
            }
            _ => {}
        }
        if d.read_only || d.mode == Mode::Read {
            return;
        }
        let lang = d.lang();
        let mut f = |d: &mut Doc| {
            let b = &mut d.buf;
            let each = |b: &mut crate::buffer::Buffer, g: &dyn Fn(&str) -> String| ops::lines_op(b, true, |v| v.iter().map(|l| g(l)).collect());
            match o {
                Op::Dup => ops::duplicate(b),
                Op::DelLine => ops::delete_line(b),
                Op::LineUp => ops::move_lines(b, true),
                Op::LineDown => ops::move_lines(b, false),
                Op::Join => ops::join_lines(b),
                Op::SplitL => ops::split_lines(b, 80),
                Op::Transpose => ops::transpose(b),
                Op::BlankAbove => ops::blank_line(b, true),
                Op::BlankBelow => ops::blank_line(b, false),
                Op::SortAsc => ops::lines_op(b, true, |mut v| {
                    v.sort();
                    v
                }),
                Op::SortDesc => ops::lines_op(b, true, |mut v| {
                    v.sort_by(|a, b| b.cmp(a));
                    v
                }),
                Op::SortNum => ops::lines_op(b, true, |mut v| {
                    v.sort_by(|a, b| ops::natural(a, b));
                    v
                }),
                Op::Reverse => ops::lines_op(b, true, |mut v| {
                    v.reverse();
                    v
                }),
                Op::Dedup => ops::lines_op(b, true, |v| {
                    let mut seen = std::collections::HashSet::new();
                    v.into_iter().filter(|l| seen.insert(l.clone())).collect()
                }),
                Op::NoEmpty => ops::lines_op(b, true, |v| v.into_iter().filter(|l| !l.trim().is_empty()).collect()),
                Op::Upper => ops::map_sel(b, |s| s.to_uppercase()),
                Op::Lower => ops::map_sel(b, |s| s.to_lowercase()),
                Op::Proper => ops::map_sel(b, ops::proper),
                Op::Sentence => ops::map_sel(b, ops::sentence),
                Op::Invert => ops::map_sel(b, ops::invert),
                Op::TrimEnd => each(b, &|l| l.trim_end().to_string()),
                Op::TrimStart => each(b, &|l| l.trim_start().to_string()),
                Op::TrimBoth => each(b, &|l| l.trim().to_string()),
                Op::TabToSpace => each(b, &|l| {
                    let mut x = 0;
                    let mut o = String::new();
                    for c in l.chars() {
                        if c == '\t' {
                            let n = 4 - x % 4;
                            o.push_str(&" ".repeat(n));
                            x += n;
                        } else {
                            o.push(c);
                            x += crate::buffer::cw(c);
                        }
                    }
                    o
                }),
                Op::SpaceToTab => each(b, &|l| {
                    let n = l.len() - l.trim_start_matches(' ').len();
                    format!("{}{}{}", "\t".repeat(n / 4), " ".repeat(n % 4), &l[n..])
                }),
                Op::Indent => ops::indent(b),
                Op::Outdent => ops::outdent(b),
                Op::Comment => match lang {
                    Some(l) if !l.line.is_empty() => ops::toggle_comment(b, l.line),
                    Some(l) if l.block.is_some() => {
                        let (x, y) = l.block.unwrap();
                        ops::toggle_block_comment(b, x, y)
                    }
                    _ => ops::toggle_comment(b, "//"),
                },
                Op::BlockComment => {
                    let (x, y) = lang.and_then(|l| l.block).unwrap_or(("/*", "*/"));
                    ops::toggle_block_comment(b, x, y)
                }
                Op::DateShort => b.insert(&now(false), false),
                Op::DateLong => b.insert(&now(true), false),
                _ => {}
            }
        };
        if d.mode == Mode::Editor && d.is_md() && d.live.is_none() {
            match o {
                Op::DateShort => return d.rich_insert_md(&now(false)),
                Op::DateLong => return d.rich_insert_md(&now(true)),
                Op::Indent | Op::Outdent => return d.rich_indent(o == Op::Indent),
                _ => {}
            }
            if d.rich.active() {
                d.rich_block(&mut f);
                d.rich.focus = true;
            }
        } else if d.live.is_some() {
            d.live = None;
            f(d);
        } else {
            f(d);
            d.ed.reveal = true;
            d.ed.want_focus = true;
        }
        if let Some(d) = self.docs.get_mut(self.active) {
            d.edited = Instant::now();
        }
    }

    /// Ganti di semua berkas hasil pencarian.
    pub fn replace_in_files(&mut self) {
        let (q, with, case) = (self.search.q.clone(), self.search.with.clone(), self.search.case);
        let Ok(re) = regex::RegexBuilder::new(&regex::escape(&q)).case_insensitive(!case).build() else { return };
        let mut files: Vec<PathBuf> = self.search.results.iter().map(|r| r.0.clone()).collect();
        files.sort();
        files.dedup();
        let (mut nf, mut n, mut bad) = (0, 0, 0);
        for f in files {
            // dokumen terbuka: ubah di penyangga agar bisa diurungkan
            if let Some(d) = self.docs.iter_mut().find(|d| d.path.as_deref() == Some(f.as_path())) {
                let t = d.buf.text();
                let k = re.find_iter(&t).count();
                if k > 0 {
                    d.live = None;
                    d.buf.set_text(&re.replace_all(&t, regex::NoExpand(&with)));
                    d.edited = Instant::now();
                    n += k;
                    nf += 1;
                }
                continue;
            }
            let Ok((t, enc, eol)) = textfile::load(&f) else { continue };
            let k = re.find_iter(&t).count();
            if k == 0 {
                continue;
            }
            match textfile::save(&f, &re.replace_all(&t, regex::NoExpand(&with)), enc, eol) {
                Ok(_) => {
                    n += k;
                    nf += 1;
                }
                Err(_) => bad += 1,
            }
        }
        self.search.results.clear();
        let mut m = trf("{0} replaced in {1} files", &[&n, &nf]);
        if bad > 0 {
            m += &trf(", {0} files could not be written", &[&bad]);
        }
        self.say(m);
    }

    /// Lompat ke baris sesuai mode tampilan.
    pub fn jump_line(&mut self, line: usize) {
        let Some(d) = self.docs.get_mut(self.active) else { return };
        self.home_active = false;
        if d.mode == Mode::Read {
            d.mode = Mode::Live;
        }
        if d.mode == Mode::Editor && d.is_md() {
            d.live = None;
            let p = d.buf.clamp(Pos::new(line, 0));
            let off = d.buf.byte_offset(p);
            d.rich_goto(off);
            d.view.jump = Some(d.view.block_at(off));
        } else if d.mode == Mode::Live && d.is_md() {
            d.live = None;
            d.view.update(&d.buf.text(), d.buf.rev);
            let p = d.buf.clamp(Pos::new(line, 0));
            let off = d.buf.byte_offset(p);
            let i = d.view.block_at(off);
            d.view.jump = Some(i);
            d.live_block(i, None);
        } else {
            let Doc { ed, buf, .. } = d;
            ed.goto(buf, Pos::new(line, 0));
        }
    }
    fn center(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let ws = self.ws();
        let (dark, size) = (self.st.dark, self.st.size);
        let p = theme::pal(dark);
        let Some(d) = self.docs.get_mut(self.active) else { return };
        let is_md = d.is_md();
        let mode = if is_md { d.mode } else { Mode::Source };
        let mut acts = Vec::new();
        let mut paste = None;
        let mut cmds = Vec::new();
        let opts = Opts { size, wrap: self.st.wrap, numbers: self.st.numbers, whitespace: self.st.whitespace, markdown: is_md, lang: d.lang(), guides: self.st.guides && !is_md, dark, read_only: d.read_only };
        let rect = ui.available_rect_before_wrap();
        let split_x = rect.left() + (rect.width() * self.st.split.clamp(0.15, 0.85)).round();
        let (er, pr) = match mode {
            Mode::Source => (Some(rect), None),
            Mode::Split => (Some(rect.with_max_x(split_x - 2.0)), Some(rect.with_min_x(split_x + 2.0))),
            _ => (None, Some(rect)),
        };
        let mut scrolled = false;
        if let Some(r) = er {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(("edit", d.uid)));
            let top = d.ed.top_line;
            let o = d.ed.ui(&mut c, &mut d.buf, &opts);
            if o.changed {
                d.edited = Instant::now();
            }
            paste = o.paste_image;
            scrolled = (d.ed.top_line - top).abs() > 0.001;
            // menu konteks
            let resp = ui.interact(r, Id::unique(("ctx", d.uid)), Sense::hover());
            let rc = ui.input(|i| i.pointer.secondary_clicked()) && resp.hovered();
            if rc || egui::Popup::is_id_open(&ctx, resp.id.with("pop")) {
                let mut pop = egui::Popup::from_response(&resp).id(resp.id.with("pop")).at_pointer_fixed().kind(egui::PopupKind::Menu).close_behavior(egui::PopupCloseBehavior::CloseOnClick);
                if rc {
                    pop = pop.open_memory(Some(egui::SetOpenCommand::Bool(true)));
                } else {
                    pop = pop.open_memory(None);
                }
                pop.show(|ui| {
                    crate::ui::popup_style(ui);
                    for (c, t) in [(Cmd::Cut, tr("Cut")), (Cmd::Copy, tr("Copy")), (Cmd::Paste, tr("Paste")), (Cmd::Bold, tr("Bold")), (Cmd::Italic, tr("Italic")), (Cmd::Code, tr("Code")), (Cmd::Link, tr("Link")), (Cmd::Image, tr("Insert image…")), (Cmd::Table, tr("Table…")), (Cmd::FormatTable, tr("Format table"))] {
                        if crate::ui::item(ui, p, None, t, "", true) {
                            cmds.push(c);
                        }
                    }
                });
            }
        }
        if mode == Mode::Split {
            let bar = egui::Rect::from_x_y_ranges(split_x - 2.0..=split_x + 2.0, rect.y_range());
            let r = ui.interact(bar.expand2(vec2(3.0, 0.0)), Id::unique("splitbar"), Sense::drag());
            ui.painter().rect_filled(bar, 0.0, if r.hovered() || r.dragged() { p.link } else { p.border });
            if r.hovered() || r.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if let (true, Some(q)) = (r.dragged(), r.interact_pointer_pos()) {
                self.st.split = ((q.x - rect.left()) / rect.width()).clamp(0.15, 0.85);
            }
        }
        if let Some(r) = pr {
            d.refresh_view();
            if d.view.rev != d.buf.rev {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            let over_prev = ui.rect_contains_pointer(r);
            // sinkron gulir: editor -> pratinjau
            if mode == Mode::Split && !over_prev && (scrolled || d.sync == -1.0) && !d.view.tree.blocks.is_empty() {
                d.sync = d.ed.top_line;
                let line = d.ed.top_line as usize;
                let off = d.buf.byte_offset(Pos::new(line.min(d.buf.lines.len() - 1), 0));
                let i = d.view.block_at(off);
                let b = &d.view.tree.blocks[i].src;
                let frac = if off >= b.start && b.end > b.start { (off - b.start) as f32 / (b.end - b.start) as f32 } else { 0.0 };
                d.view.set_y = Some(d.view.y_of(i, frac, size));
                if line == 0 {
                    d.view.set_y = Some(0.0);
                }
            }
            let (prev_top, prev_frac) = (d.view.top_block, d.view.top_frac);
            if mode == Mode::Live && d.live.is_none() && d.buf.len_bytes() == 0 {
                d.live_block(usize::MAX, None);
            }
            let editor = mode == Mode::Editor;
            let rid = Id::unique(("rich", d.uid));
            if editor {
                if d.buf.len_bytes() > 2_000_000 {
                    // urai ulang tiap ketikan terlalu berat
                    d.mode = Mode::Live;
                    self.status = (tr("This file is too large for the Editor view; using Live.").into(), Instant::now());
                }
                if d.live.is_none() {
                    d.view.update(&d.buf.text(), d.buf.rev);
                    d.rich_sync();
                    if d.buf.len_bytes() == 0 && !d.rich.active() {
                        d.rich_virt(0, "");
                    }
                }
                ui.interact(r, rid, Sense::focusable_noninteractive());
                if std::mem::take(&mut d.rich.focus) && d.live.is_none() {
                    ctx.memory_mut(|m| m.request_focus(rid));
                    d.rich.blink = ctx.input(|i| i.time);
                }
                if ctx.memory(|m| m.has_focus(rid)) && d.live.is_none() && d.rich.active() {
                    ctx.memory_mut(|m| m.set_focus_lock_filter(rid, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false }));
                    // menu garis miring
                    if let Some(c) = slash_rich(ui, d, r) {
                        cmds.push(c);
                    }
                    if let Some(i) = d.rich_input(ui) {
                        paste = Some(i);
                    }
                }
                if !ctx.input(|i| i.pointer.primary_down()) {
                    d.rich.dragging = false;
                }
            }
            let range = if mode == Mode::Live || editor && d.live.is_some() { d.live_range() } else if let Some(v) = d.rich.virt.as_ref().filter(|_| editor) {
                let i = d.view.tree.blocks.partition_point(|b| b.src.start < v.off.max(1) && b.src.start < v.off);
                Some(i..i)
            } else {
                None
            };
            let (dir, root) = (d.dir(ws.as_deref()), d.root(ws.as_deref()));
            let focused = ctx.memory(|m| m.has_focus(rid));
            let src = if editor { d.buf.text() } else { String::new() };
            let rich_st = std::mem::take(&mut d.rich);
            let mut cx = Ctx { images: &mut self.images, dark, size: size + 1.0, doc_dir: dir, root, live: mode == Mode::Live, acts: vec![], caret: None, rich: editor.then(|| crate::preview::RichCx { st: &rich_st, focused, geoms: vec![], evs: vec![], revealed: false }), src };
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(("prev", d.uid)));
            let mut ev = LiveEv::default();
            {
                let Doc { view, live, uid, .. } = d;
                let mut draw;
                let mut vdraw;
                let edit: Option<(std::ops::Range<usize>, &mut dyn FnMut(&mut egui::Ui))> = match (range.clone(), live) {
                    (Some(r), None) if rich_st.virt.is_some() => {
                        let st = &rich_st;
                        vdraw = move |ui: &mut egui::Ui| virt_ui(ui, st, size + 1.0, dark, focused);
                        Some((r, &mut vdraw))
                    }
                    (Some(r), Some(l)) => {
                        let id = live_id(*uid, l.seq);
                        let evr = &mut ev;
                        draw = move |ui: &mut egui::Ui| live_ui(ui, l, id, size, dark, evr);
                        Some((r, &mut draw))
                    }
                    _ => None,
                };
                view.ui(&mut c, &mut cx, Id::unique(("pv", *uid)), edit);
            }
            acts = cx.acts;
            let rich_out = cx.rich.map(|r| (r.geoms, r.evs, r.revealed));
            d.rich = rich_st;
            if let Some((g, evs, revealed)) = rich_out {
                d.rich.geoms = g;
                if revealed || d.rich.virt.is_some() {
                    d.rich.reveal = false;
                }
                let n = evs.len();
                for e in evs {
                    d.rich_event(e);
                }
                if n > 0 {
                    ctx.request_repaint();
                }
                // kursor di luar layar: gulir ke bloknya
                if std::mem::take(&mut d.rich.reveal) {
                    if let Some(s) = d.rich.leaf {
                        if !d.rich.geoms.iter().any(|k| k.start == s) {
                            d.view.jump = Some(d.view.block_at(s));
                        } else {
                            d.rich.reveal = true;
                        }
                        ctx.request_repaint();
                    }
                }
            }
            if ev.changed {
                if ev.step {
                    d.buf.break_group();
                }
                d.live_apply();
                if ev.step {
                    d.buf.break_group();
                }
            }
            if let Some(s) = ev.slash {
                if let Some(l) = &mut d.live {
                    l.text.clear();
                    l.caret = Some(0);
                }
                d.live_apply();
                cmds.push(s);
            }
            if ev.paste.is_some() {
                paste = ev.paste;
            }
            if let Some(u) = ev.undo {
                d.undo_redo(u);
                ctx.request_repaint();
            } else if let Some(k) = ev.mv {
                if let Some(r) = range {
                    d.refresh_view();
                    if k < 0 && r.start > 0 {
                        d.live_block(r.start - 1, None);
                    } else if k > 0 && r.end < d.view.tree.blocks.len() {
                        d.live_block(r.end, None);
                        if let Some(l) = &mut d.live {
                            l.caret = Some(0);
                        }
                    }
                }
            } else if ev.done && !acts.iter().any(|a| matches!(a, Act::Edit(..))) {
                d.live = None;
            }
            // pratinjau -> editor
            if mode == Mode::Split && over_prev && (d.view.top_block != prev_top || (d.view.top_frac - prev_frac).abs() > 0.01) && d.sync != -2.0 {
                if let Some(b) = d.view.tree.blocks.get(d.view.top_block) {
                    let off = b.src.start + ((b.src.end - b.src.start) as f32 * d.view.top_frac) as usize;
                    let line = d.buf.pos_of(off).line;
                    d.ed.scroll.y = d.buf.row_of_line(line) as f32 * d.ed.row_h;
                    ctx.request_repaint();
                }
            }
            if d.sync == -2.0 {
                d.sync = 0.0;
            }
        }
        ui.advance_cursor_after_rect(rect);
        if let Some(i) = paste {
            if let Some(b) = images::to_png(&i) {
                self.insert_image_bytes(&b);
            }
        }
        for a in acts {
            self.act(a, false, &ctx);
        }
        for c in cmds {
            self.run(c, &ctx);
        }
    }
}

/// Baris kosong sementara pada mode Editor.
fn virt_ui(ui: &mut egui::Ui, st: &crate::rich::Rich, size: f32, dark: bool, focused: bool) {
    let p = theme::pal(dark);
    let Some(v) = &st.virt else { return };
    let h = v.pre.chars().take_while(|c| *c == '#').count();
    let k = if h > 0 { [2.0, 1.5, 1.25, 1.0, 0.875, 0.85][(h - 1).min(5)] } else { 1.0 };
    let mark = match v.pre.trim() {
        "" => String::new(),
        "-" => "•  ".into(),
        "- [ ]" => "☐  ".into(),
        "- [x]" => "☑  ".into(),
        ">" => "┃ ".into(),
        s if s.starts_with('#') => String::new(),
        s => format!("{s}  "),
    };
    let (j, lens) = crate::rich::job(&st.cells, p, size * k, h > 0, p.fg);
    let g = ui.painter().layout_job(j);
    let m = ui.painter().layout_no_wrap(mark.clone(), egui::FontId::proportional(size * k), p.muted);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), size * k * 1.5), Sense::hover());
    let x = rect.left() + m.size().x;
    ui.painter().galley(egui::pos2(rect.left(), rect.center().y - m.size().y / 2.0), m, p.muted);
    if st.cells.is_empty() {
        ui.painter().text(egui::pos2(x + 3.0, rect.center().y), egui::Align2::LEFT_CENTER, tr("Type, or / for blocks"), egui::FontId::proportional(size * k), p.muted.gamma_multiply(0.7));
    }
    let disp: usize = lens.iter().take(st.caret).sum();
    let c = g.pos_from_cursor(egui::text::CCursor::new(disp));
    ui.painter().galley(egui::pos2(x, rect.top()), g, p.fg);
    if focused {
        let t = ui.input(|i| i.time) - st.blink;
        if t % 1.06 < 0.53 {
            ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(x + c.left(), rect.top() + 2.0), vec2(1.6, rect.height() - 4.0)), 0.0, p.fg);
        }
        ui.ctx().request_repaint_after_secs((0.53 - (t % 0.53)) as f32 + 0.01);
    }
    if st.reveal {
        ui.scroll_to_rect(rect.expand(24.0), None);
    }
}

const SLASH: [(Cmd, &str); 15] = [
    (Cmd::H(1), "Heading 1"),
    (Cmd::H(2), "Heading 2"),
    (Cmd::H(3), "Heading 3"),
    (Cmd::Bullet, "Bullet list"),
    (Cmd::Number, "Numbered list"),
    (Cmd::Task, "Task list"),
    (Cmd::Quote, "Quote"),
    (Cmd::CodeBlock, "Code block"),
    (Cmd::Table, "Table"),
    (Cmd::Image, "Image"),
    (Cmd::Rule, "Horizontal rule"),
    (Cmd::Alert(0), "Alert Note"),
    (Cmd::Alert(3), "Alert Warning"),
    (Cmd::Details, "Collapsible section"),
    (Cmd::Math, "Formula"),
];

/// Menu "/" pada mode Editor: ketik untuk menyaring, Enter memilih yang pertama.
fn slash_rich(ui: &egui::Ui, d: &mut Doc, r: egui::Rect) -> Option<Cmd> {
    let t: String = d.rich.cells.iter().map(|c| if let crate::rich::G::C(k) = c.g { k } else { ' ' }).collect();
    let q = t.strip_prefix('/')?.to_lowercase();
    if q.contains(['/', '\n']) || q.len() > 20 || d.rich.object.is_some() {
        return None;
    }
    let list: Vec<_> = SLASH.iter().filter(|x| tr(x.1).to_lowercase().contains(&q) || x.1.to_lowercase().contains(&q)).collect();
    if list.is_empty() {
        return None;
    }
    if ui.ctx().input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        d.rich_clear_slash();
        return Some(list[0].0);
    }
    let p = *theme::pal(ui.visuals().extreme_bg_color.r() < 128);
    let at = d.rich.leaf.and_then(|s| d.rich.geoms.iter().find(|g| g.start == s)).map(|g| g.rect.left_bottom()).unwrap_or(r.left_top() + vec2(80.0, 120.0));
    let at = if d.rich.virt.is_some() { d.rich.geoms.last().map(|g| g.rect.left_bottom() + vec2(0.0, 40.0)).unwrap_or(at) } else { at };
    let at = egui::pos2(at.x, at.y.min(r.bottom() - 120.0));
    let mut hit = None;
    egui::Area::new(Id::unique("slash")).order(egui::Order::Foreground).fixed_pos(at).constrain(true).show(ui.ctx(), |ui| {
        egui::Frame::menu(ui.style()).show(ui, |ui| {
            crate::ui::popup_style(ui);
            for x in &list {
                if crate::ui::item(ui, &p, None, tr(x.1), "", true) {
                    hit = Some(x.0);
                }
            }
        });
    });
    hit.map(|c| {
        d.rich_clear_slash();
        c
    })
}

#[derive(Default)]
struct LiveEv {
    changed: bool,
    done: bool,
    mv: Option<i32>,
    /// true = urungkan, false = ulangi
    undo: Option<bool>,
    /// perubahan struktur: pisahkan langkah undo
    step: bool,
    slash: Option<Cmd>,
    paste: Option<Arc<egui::ColorImage>>,
}

/// Enter, Tab, dan undo pintar di dalam blok langsung.
fn live_keys(ui: &egui::Ui, l: &mut Live, id: Id, ev: &mut LiveEv) {
    let ctx = ui.ctx().clone();
    let key = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
    if key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || key(Modifiers::COMMAND, Key::Y) {
        ev.undo = Some(false);
        return;
    }
    if key(Modifiers::COMMAND, Key::Z) {
        ev.undo = Some(true);
        return;
    }
    let soft = key(Modifiers::SHIFT, Key::Enter);
    if soft || key(Modifiers::NONE, Key::Enter) {
        live_mini(&ctx, l, id, &mut |d| {
            let b = &mut d.buf;
            let line = b.sel.range().0.line;
            let t = b.lines[line].trim_start().to_string();
            let st = crate::hl::states(&b.lines, true)[line];
            let raw = soft || st != 0 || t.starts_with("```") || t.starts_with("~~~") || t.starts_with('|') || t.starts_with('<') || t.is_empty();
            if raw {
                b.insert("\n", false);
            } else if ops::marker(&t) > 0 && !t.starts_with('#') {
                ops::newline(b);
            } else {
                // paragraf/judul: Enter memulai paragraf baru
                b.insert("\n\n", false);
            }
        });
        ev.changed = true;
        ev.step = true;
        return;
    }
    let back = key(Modifiers::SHIFT, Key::Tab);
    if back || key(Modifiers::NONE, Key::Tab) {
        live_mini(&ctx, l, id, &mut |d| {
            if !ops::next_cell(&mut d.buf, back) {
                if back { ops::outdent(&mut d.buf) } else { ops::indent(&mut d.buf) }
            }
        });
        ev.changed = true;
        ev.step = true;
    }
}

fn live_ui(ui: &mut egui::Ui, l: &mut Live, id: Id, size: f32, dark: bool, ev: &mut LiveEv) {
    let p = theme::pal(dark);
    if ui.memory(|m| m.has_focus(id)) {
        live_keys(ui, l, id, ev);
    }
    let mut lay = |ui: &egui::Ui, t: &dyn egui::TextBuffer, w: f32| {
        let mut j = egui::text::LayoutJob::default();
        let lines: Vec<String> = t.as_str().split('\n').map(String::from).collect();
        let st = crate::hl::states(&lines, true);
        for (i, s) in lines.iter().enumerate() {
            let f = |c: Color32, b: bool| egui::TextFormat { font_id: egui::FontId::new(size, if b { theme::mono_bold() } else { egui::FontFamily::Monospace }), color: c, ..Default::default() };
            if i > 0 {
                j.append("\n", 0.0, f(p.fg, false));
            }
            for (a, b, k) in crate::hl::markdown(s, st[i], p) {
                j.append(&s[a..b], 0.0, f(k.color, k.bold));
            }
        }
        j.wrap.max_width = w;
        ui.painter().layout_job(j)
    };
    let pre = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.modifiers.any()));
    let before = egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index.0);
    let n = l.text.chars().count();
    let out = egui::Frame::new().stroke(Stroke::new(1.0, p.link)).corner_radius(0).inner_margin(6).fill(p.bg).show(ui, |ui| {
        egui::TextEdit::multiline(&mut l.text).id(id).desired_width(f32::INFINITY).desired_rows(1).lock_focus(true).hint_text(tr("Click here to write…")).frame(egui::Frame::NONE).layouter(&mut lay).show(ui)
    });
    let r = &out.inner.response;
    if let Some(c) = l.caret.take() {
        r.request_focus();
        use egui::text::{CCursor, CCursorRange};
        let mut s = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        s.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(c.min(n)))));
        s.store(ui.ctx(), id);
        r.scroll_to_me(None);
        ui.ctx().request_repaint();
    } else if r.lost_focus() {
        ev.done = true;
    }
    if r.changed() {
        ev.changed = true;
    }
    if r.has_focus() && !pre.2 {
        if pre.0 && before == Some(0) {
            ev.mv = Some(-1);
        }
        if pre.1 && before == Some(n) {
            ev.mv = Some(1);
        }
    }
    if r.has_focus() {
        ev.paste = ui.input(|i| i.events.iter().find_map(|e| if let egui::Event::PasteImage(m) = e { Some(m.clone()) } else { None }));
    }
    if let Some(q) = l.text.strip_prefix('/').filter(|q| !q.contains(['\n', '/']) && q.len() < 20) {
        let q = q.to_lowercase();
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(260.0);
            for (c, t) in SLASH.map(|x| (x.0, tr(x.1))) {
                if t.to_lowercase().contains(&q) {
                    // tekan tetikus, bukan lepas: fokus editor hilang lebih dulu
                    let r = ui.selectable_label(false, t);
                    if r.is_pointer_button_down_on() || r.clicked() {
                        ev.slash = Some(c);
                        ev.done = false;
                    }
                }
            }
        });
    }
}
