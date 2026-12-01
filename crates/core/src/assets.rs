//! Satu folder `assets` per proyek, dirujuk lewat jalur relatif seperti repositori GitHub.
use crate::i18n::tr;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
};

pub const DIR: &str = "assets";
pub const IMG_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff"];

pub fn is_image(p: &Path) -> bool {
    ext(p).map(|e| IMG_EXT.contains(&e.as_str())).unwrap_or(false)
}
pub fn is_markdown(p: &Path) -> bool {
    matches!(ext(p).as_deref(), Some("md" | "markdown" | "mdown" | "mkd"))
}
pub fn ext(p: &Path) -> Option<String> {
    p.extension().map(|e| e.to_string_lossy().to_lowercase())
}

/// Slug nama berkas: huruf kecil, angka, tanda hubung.
pub fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            o.push(c.to_ascii_lowercase());
        } else if c.is_alphanumeric() {
            o.extend(c.to_lowercase());
        } else if !o.ends_with('-') && !o.is_empty() {
            o.push('-');
        }
    }
    let o = o.trim_end_matches('-').to_string();
    if o.is_empty() { "dokumen".into() } else { o.chars().take(60).collect() }
}

/// Akar proyek: folder kerja bila memuat berkas, jika tidak folder ber-.git terdekat, jika tidak folder berkas itu.
pub fn project_root(file: &Path, workspace: Option<&Path>) -> PathBuf {
    let dir = file.parent().unwrap_or(Path::new("."));
    if let Some(w) = workspace {
        if file.starts_with(w) {
            return w.to_path_buf();
        }
    }
    dir.ancestors().find(|a| a.join(".git").exists()).unwrap_or(dir).to_path_buf()
}

/// Jalur relatif dari folder `from` ke `to`, memakai garis miring.
pub fn relative(from: &Path, to: &Path) -> Option<String> {
    let (a, b): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    // Linux membedakan huruf besar/kecil pada nama berkas
    let f = |c: &Component| {
        let s = c.as_os_str().to_string_lossy().into_owned();
        if cfg!(target_os = "linux") { s } else { s.to_lowercase() }
    };
    let same = |x: &Component, y: &Component| f(x) == f(y);
    let k = a.iter().zip(&b).take_while(|(x, y)| same(x, y)).count();
    if k == 0 {
        return None;
    }
    let mut v: Vec<String> = vec!["..".into(); a.len() - k];
    v.extend(b[k..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    Some(v.join("/"))
}

pub fn url_encode(p: &str) -> String {
    let mut o = String::new();
    for c in p.chars() {
        match c {
            ' ' => o += "%20",
            '(' => o += "%28",
            ')' => o += "%29",
            '<' => o += "%3C",
            '>' => o += "%3E",
            '%' => o += "%25",
            '#' => o += "%23",
            '?' => o += "%3F",
            _ => o.push(c),
        }
    }
    o
}
pub fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                o.push(v);
                i += 3;
                continue;
            }
        }
        o.push(b[i]);
        i += 1;
    }
    String::from_utf8(o).unwrap_or_else(|_| s.to_string())
}

/// Kenali format dari isi, bukan dari nama.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG") {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.starts_with(b"GIF8") {
        Some("gif")
    } else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else if b.starts_with(b"BM") {
        Some("bmp")
    } else if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        Some("tif")
    } else {
        let head = String::from_utf8_lossy(&b[..b.len().min(400)]).to_lowercase();
        head.contains("<svg").then_some("svg")
    }
}

pub fn hash(b: &[u8]) -> u64 {
    // FNV-1a 64
    b.iter().fold(0xcbf29ce484222325, |h, x| (h ^ *x as u64).wrapping_mul(0x100000001b3))
}

/// Penulis aset untuk satu dokumen. Gambar dengan isi sama ditulis sekali saja.
pub struct Assets {
    pub dir: PathBuf,
    doc_dir: PathBuf,
    prefix: String,
    seen: HashMap<u64, PathBuf>,
    next: usize,
    pub written: Vec<PathBuf>,
}

impl Assets {
    pub fn new(root: &Path, doc_dir: &Path, name: &str) -> Assets {
        let dir = root.join(DIR);
        let prefix = slug(name);
        let mut seen = HashMap::new();
        // pakai ulang berkas lama dengan isi identik (konversi ulang tidak menggandakan)
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                let own = p.file_name().map(|n| n.to_string_lossy().starts_with(&prefix)).unwrap_or(false);
                if own && is_image(&p) {
                    if let Ok(b) = fs::read(&p) {
                        seen.insert(hash(&b), p);
                    }
                }
            }
        }
        Assets { dir, doc_dir: doc_dir.to_path_buf(), prefix, seen, next: 1, written: vec![] }
    }

    fn link(&self, p: &Path) -> String {
        url_encode(&relative(&self.doc_dir, p).unwrap_or_else(|| p.to_string_lossy().replace('\\', "/")))
    }

    /// Simpan dan kembalikan URL relatif untuk Markdown.
    pub fn add(&mut self, bytes: &[u8], fallback_ext: &str) -> io::Result<String> {
        let h = hash(bytes);
        if let Some(p) = self.seen.get(&h) {
            if fs::read(p).map(|b| b == bytes).unwrap_or(false) {
                return Ok(self.link(&p.clone()));
            }
        }
        fs::create_dir_all(&self.dir)?;
        let ext = sniff(bytes).unwrap_or(fallback_ext);
        let p = loop {
            let p = self.dir.join(format!("{}-{:03}.{ext}", self.prefix, self.next));
            self.next += 1;
            // nomor unik lintas ekstensi
            if !IMG_EXT.iter().any(|e| p.with_extension(e).exists()) && !p.exists() {
                break p;
            }
        };
        fs::write(&p, bytes)?;
        self.seen.insert(h, p.clone());
        self.written.push(p.clone());
        Ok(self.link(&p))
    }
}

/// Salin gambar ke assets bila belum ada di dalam proyek; kembalikan URL relatif.
pub fn import_file(src: &Path, root: &Path, doc_dir: &Path) -> io::Result<String> {
    if src.starts_with(root) {
        if let Some(r) = relative(doc_dir, src) {
            return Ok(url_encode(&r));
        }
    }
    let b = fs::read(src)?;
    let stem = src.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    Assets::new(root, doc_dir, &stem).add(&b, &ext(src).unwrap_or("bin".into()))
}

// ---------------------------------------------------------------- pemindaian tautan

#[derive(Clone, Debug)]
pub struct Link {
    pub file: PathBuf,
    pub line: usize,
    pub target: String,
    pub resolved: Option<PathBuf>,
}

#[derive(Default, Debug)]
pub struct Report {
    pub broken: Vec<Link>,
    pub unused: Vec<PathBuf>,
    /// berkas aset -> jumlah rujukan
    pub uses: BTreeMap<PathBuf, usize>,
    pub remote: Vec<Link>,
}

pub fn is_remote(u: &str) -> bool {
    u.starts_with("//") || u.split_once(':').map(|(s, _)| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-')).unwrap_or(false)
}

/// Tautan lokal -> jalur. `/x` relatif terhadap akar proyek, seperti di GitHub.
pub fn resolve(url: &str, doc_dir: &Path, root: &Path) -> Option<PathBuf> {
    if url.is_empty() || url.starts_with('#') || is_remote(url) {
        return None;
    }
    let path = url.split(['#', '?']).next().unwrap_or("");
    let path = url_decode(path);
    let full = match path.strip_prefix('/') {
        Some(r) => root.join(r),
        None => doc_dir.join(&path),
    };
    Some(clean(&full))
}

pub fn clean(p: &Path) -> PathBuf {
    let mut o = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !o.pop() {
                    o.push("..");
                }
            }
            c => o.push(c.as_os_str()),
        }
    }
    o
}

/// Semua (tautan, rentang byte) dalam teks: sintaks Markdown dan HTML src/href.
pub fn links_in(text: &str) -> Vec<(String, usize)> {
    use pulldown_cmark::{Event, Options, Parser, Tag};
    let mut v = Vec::new();
    let html = regex::Regex::new(r#"(?i)\b(?:src|href)\s*=\s*["']([^"']+)["']"#).unwrap();
    for (e, r) in Parser::new_ext(text, Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES | Options::ENABLE_TASKLISTS).into_offset_iter() {
        match e {
            Event::Start(Tag::Link { dest_url, .. }) | Event::Start(Tag::Image { dest_url, .. }) => v.push((dest_url.to_string(), r.start)),
            Event::Html(h) | Event::InlineHtml(h) => {
                for c in html.captures_iter(&h) {
                    v.push((c[1].to_string(), r.start));
                }
            }
            _ => {}
        }
    }
    v
}

pub fn walk(root: &Path, f: &mut dyn FnMut(&Path)) {
    fn go(d: &Path, depth: usize, f: &mut dyn FnMut(&Path)) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            let n = e.file_name();
            let n = n.to_string_lossy();
            if t.is_symlink() {
                continue;
            }
            if t.is_dir() {
                if depth < 24 && !matches!(n.as_ref(), ".git" | "node_modules" | "target" | ".vs" | ".idea") {
                    go(&e.path(), depth + 1, f);
                }
            } else {
                f(&e.path());
            }
        }
    }
    go(root, 0, f)
}

fn key(p: &Path) -> String {
    let s = clean(p).to_string_lossy().into_owned();
    if cfg!(windows) {
        s.to_lowercase().replace('\\', "/")
    } else if cfg!(target_os = "macos") {
        s.to_lowercase()
    } else {
        s
    }
}

/// Periksa tautan rusak dan aset yang tak dirujuk.
pub fn check(root: &Path) -> Report {
    let mut rep = Report::default();
    let mut mds = Vec::new();
    let mut files = HashSet::new();
    let mut images = Vec::new();
    let assets_dir = root.join(DIR);
    walk(root, &mut |p| {
        files.insert(key(p));
        if is_markdown(p) {
            mds.push(p.to_path_buf());
        }
        if p.starts_with(&assets_dir) {
            images.push(p.to_path_buf());
        }
    });
    let mut used: HashMap<String, usize> = HashMap::new();
    mds.sort();
    for m in &mds {
        let Ok((text, ..)) = crate::textfile::load(m) else { continue };
        let dir = m.parent().unwrap_or(root);
        for (u, off) in links_in(&text) {
            let line = text[..off].matches('\n').count() + 1;
            let l = Link { file: m.clone(), line, resolved: resolve(&u, dir, root), target: u.clone() };
            if let Some(p) = &l.resolved {
                let k = key(p);
                if files.contains(&k) {
                    *used.entry(k).or_default() += 1;
                } else if !p.is_dir() {
                    rep.broken.push(l);
                }
            } else if is_remote(&u) && !u.starts_with("data:") && !u.starts_with("mailto:") {
                rep.remote.push(l);
            }
        }
    }
    images.sort();
    for i in images {
        let n = used.get(&key(&i)).copied().unwrap_or(0);
        if n == 0 {
            rep.unused.push(i.clone());
        }
        rep.uses.insert(i, n);
    }
    rep
}

/// Ganti nama/pindah berkas sekaligus memperbarui rujukannya di semua Markdown proyek.
/// Mengembalikan daftar Markdown yang berubah.
pub fn rename_with_refs(root: &Path, from: &Path, to: &Path) -> io::Result<Vec<PathBuf>> {
    if to.exists() && key(from) != key(to) {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, tr("the target file already exists")));
    }
    let mut mds = Vec::new();
    walk(root, &mut |p| {
        if is_markdown(p) {
            mds.push(p.to_path_buf());
        }
    });
    fs::rename(from, to)?;
    let fk = key(from);
    let mut changed = Vec::new();
    for m in mds {
        if key(&m) == fk {
            continue;
        }
        let Ok((text, enc, eol)) = crate::textfile::load(&m) else { continue };
        let dir = m.parent().unwrap_or(root);
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (u, _) in links_in(&text) {
            if resolve(&u, dir, root).map(|p| key(&p) == fk).unwrap_or(false) {
                let path_part = u.split(['#', '?']).next().unwrap_or("");
                let tail = &u[path_part.len()..];
                let new = if u.starts_with('/') { relative(root, to).map(|r| format!("/{r}")) } else { relative(dir, to) };
                if let Some(n) = new {
                    pairs.push((u.clone(), url_encode(&n) + tail));
                }
            }
        }
        pairs.sort();
        pairs.dedup();
        if pairs.is_empty() {
            continue;
        }
        let mut t = text.clone();
        for (a, b) in &pairs {
            // hanya bentuk tautan: ](url  <url>  "url"  ]: url
            for (l, r) in [("](", ")"), ("](", " "), ("](<", ">"), ("\"", "\""), ("'", "'"), ("]: ", "\n"), ("]: ", " ")] {
                t = t.replace(&format!("{l}{a}{r}"), &format!("{l}{b}{r}"));
            }
        }
        if t != text {
            crate::textfile::save(&m, &t, enc, eol)?;
            changed.push(m);
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aim-test-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake";
    #[test]
    fn add_dedup_and_links() {
        let d = tmp("a");
        let doc = d.join("docs");
        fs::create_dir_all(&doc).unwrap();
        let mut a = Assets::new(&d, &doc, "Laporan Akhir 2026");
        let u = a.add(PNG, "bin").unwrap();
        assert_eq!(u, "../assets/laporan-akhir-2026-001.png");
        assert_eq!(a.add(PNG, "bin").unwrap(), u);
        let mut b = Assets::new(&d, &doc, "Laporan Akhir 2026");
        assert_eq!(b.add(PNG, "bin").unwrap(), u, "konversi ulang tidak menggandakan");
        assert_eq!(b.add(b"GIF89a", "bin").unwrap(), "../assets/laporan-akhir-2026-002.gif");
        fs::write(doc.join("x.md"), format!("![a]({u})\n\n[r](hilang.md)\n\n<img src=\"../assets/nihil.png\">\n")).unwrap();
        let r = check(&d);
        assert_eq!(r.unused.len(), 1);
        assert_eq!(r.broken.iter().map(|b| b.target.as_str()).collect::<Vec<_>>(), ["hilang.md", "../assets/nihil.png"]);
        let ch = rename_with_refs(&d, &d.join("assets/laporan-akhir-2026-001.png"), &d.join("assets/sampul baru.png")).unwrap();
        assert_eq!(ch.len(), 1);
        assert!(fs::read_to_string(doc.join("x.md")).unwrap().contains("(../assets/sampul%20baru.png)"));
        assert_eq!(check(&d).unused.len(), 1);
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn paths() {
        assert_eq!(resolve("/a/b.md#x", Path::new("D:/r/docs"), Path::new("D:/r")).unwrap(), PathBuf::from("D:/r/a/b.md"));
        assert_eq!(resolve("../a%20b.png", Path::new("D:/r/docs"), Path::new("D:/r")).unwrap(), PathBuf::from("D:/r/a b.png"));
        assert!(resolve("https://x.y", Path::new("D:/"), Path::new("D:/")).is_none());
        assert!(!is_remote("C:/x") && is_remote("mailto:a@b"));
    }
}
