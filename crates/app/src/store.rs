//! Pengaturan dan sesi (disimpan di %APPDATA%\AllInMarkdown).
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Mode {
    Source,
    Split,
    #[default]
    Live,
    /// WYSIWYG: klik tetap tampil jadi
    Editor,
    Read,
}
impl Mode {
    pub const ALL: [(Mode, &'static str); 5] = [(Mode::Editor, "Editor"), (Mode::Live, "Live"), (Mode::Split, "Split"), (Mode::Source, "Source"), (Mode::Read, "Read")];
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Saved {
    pub path: Option<PathBuf>,
    pub name: String,
    pub mode: Mode,
    pub line: usize,
    /// nama berkas cadangan bila ada perubahan belum disimpan
    pub backup: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Store {
    /// versi format, untuk memperbarui bawaan lama
    pub ver: u32,
    pub lang: String,
    pub dark: bool,
    pub size: f32,
    pub font_read: String,
    pub font_mono: String,
    /// tampilkan panduan indentasi
    pub guides: bool,
    pub wrap: bool,
    pub numbers: bool,
    pub whitespace: bool,
    pub sidebar: bool,
    pub side_tab: u8,
    pub autosave: bool,
    /// periksa saat mulai apakah aplikasi ini bawaan .md
    pub check_default: bool,
    pub mode: Mode,
    pub workspace: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub recent_dirs: Vec<PathBuf>,
    pub docs: Vec<Saved>,
    pub active: usize,
    pub split: f32,
    pub win: Option<[f32; 2]>,
}
impl Default for Store {
    fn default() -> Self {
        Store { ver: 2, lang: "en".into(), dark: false, size: 14.0, font_read: "Segoe UI".into(), font_mono: "Consolas".into(), guides: true, wrap: true, numbers: true, whitespace: false, sidebar: false, side_tab: 0, autosave: false, check_default: true, mode: Mode::Live, workspace: None, recent: vec![], recent_dirs: vec![], docs: vec![], active: 0, split: 0.5, win: None }
    }
}

pub fn dir() -> PathBuf {
    // AIM_DATA: lokasi alternatif (mode portabel / pengujian)
    if let Ok(d) = std::env::var("AIM_DATA") {
        return d.into();
    }
    PathBuf::from(std::env::var("APPDATA").unwrap_or(".".into())).join("AllInMarkdown")
}
pub fn backup_dir() -> PathBuf {
    dir().join("backup")
}

pub fn load() -> Store {
    let mut s = load_raw();
    if s.ver < 2 {
        s.ver = 2;
        s.mode = Mode::Live;
        s.sidebar = false;
        for d in &mut s.docs {
            if d.mode == Mode::Split {
                d.mode = Mode::Live;
            }
        }
    }
    s
}
fn load_raw() -> Store {
    let p = dir().join("settings.json");
    match fs::read(&p) {
        // berkas lama belum punya "ver"
        Ok(b) if !String::from_utf8_lossy(&b).contains("\"ver\"") => serde_json::from_slice::<Store>(&b).map(|s| Store { ver: 1, ..s }).unwrap_or_default(),
        Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| {
            // simpan yang rusak agar tidak hilang diam-diam
            let _ = fs::copy(&p, p.with_extension("rusak.json"));
            Store::default()
        }),
        Err(_) => Store::default(),
    }
}
pub fn save(s: &Store) {
    let _ = fs::create_dir_all(dir());
    if let Ok(b) = serde_json::to_vec_pretty(s) {
        let _ = aim_core::textfile::write_atomic(&dir().join("settings.json"), &b);
    }
}

pub fn push_recent(v: &mut Vec<PathBuf>, p: &std::path::Path) {
    v.retain(|x| x != p);
    v.insert(0, p.to_path_buf());
    v.truncate(15);
}
