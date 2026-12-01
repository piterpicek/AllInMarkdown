//! Satu dokumen terbuka (tab).
use aim_core::i18n::tr;
use crate::{
    buffer::{Buffer, Pos},
    editor::Editor,
    preview::View,
    store::Mode,
};
use aim_core::{
    assets,
    textfile::{self, Enc, Eol},
};
use std::{
    io,
    path::{Path, PathBuf},
    time::{Instant, SystemTime},
};

/// Blok yang sedang disunting pada mode Langsung.
pub struct Live {
    pub start: usize,
    pub end: usize,
    pub text: String,
    /// posisi kursor (karakter) yang diminta
    pub caret: Option<usize>,
    pub seq: u64,
}

pub struct Doc {
    pub uid: u64,
    pub path: Option<PathBuf>,
    pub name: String,
    pub buf: Buffer,
    pub ed: Editor,
    pub view: View,
    pub enc: Enc,
    pub eol: Eol,
    pub mtime: Option<SystemTime>,
    pub mode: Mode,
    pub live: Option<Live>,
    /// berubah di luar aplikasi saat ada perubahan belum disimpan
    pub conflict: bool,
    pub missing: bool,
    pub edited: Instant,
    pub backed: u64,
    pub headings: (u64, Vec<aim_core::repo::Heading>),
    pub stats: (u64, usize, usize),
    pub sync: f32,
    pub read_only: bool,
    /// bahasa pilihan pengguna; None = dari ekstensi
    pub lang: Option<&'static crate::lang::Lang>,
    seq: u64,
    pub rich: crate::rich::Rich,
}

/// Cari posisi kursor di sumber Markdown dari teks tampilan yang diklik: huruf tampilan
/// dicocokkan berurutan dengan sumber sambil melompati tanda Markdown.
pub fn find_caret(src: &str, label: &str, at: usize) -> Option<usize> {
    let s: Vec<char> = src.chars().collect();
    let l: Vec<char> = label.chars().collect();
    let want: Vec<char> = l.iter().copied().filter(|c| !c.is_whitespace()).collect();
    let before = l[..at.min(l.len())].iter().filter(|c| !c.is_whitespace()).count();
    if want.is_empty() {
        return None;
    }
    let probe = want.len().min(14);
    for start in (0..s.len()).filter(|i| s[*i] == want[0]) {
        let (mut k, mut i) = (0, start);
        let mut pos = start;
        let mut skipped = 0;
        while i < s.len() && k < want.len() {
            if s[i] == want[k] {
                k += 1;
                skipped = 0;
                if k <= before {
                    pos = i + 1;
                }
            } else if !s[i].is_whitespace() {
                skipped += 1;
                // terlalu banyak yang dilompati: bukan tempatnya (URL tautan boleh panjang)
                if skipped > if k < probe { 8 } else { 200 } {
                    break;
                }
            }
            i += 1;
        }
        if k >= before && k >= probe.min(want.len()) {
            // klik setelah spasi
            if at > 0 && l.get(at - 1).map(|c| c.is_whitespace()).unwrap_or(false) {
                while pos < s.len() && s[pos].is_whitespace() && s[pos] != '\n' {
                    pos += 1;
                }
            }
            return Some(if before == 0 { start } else { pos });
        }
    }
    None
}

pub fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl Doc {
    pub fn new(uid: u64, name: &str, text: &str, mode: Mode) -> Doc {
        Doc {
            uid,
            path: None,
            name: name.into(),
            buf: Buffer::new(text),
            ed: Editor::focused(),
            view: View::default(),
            enc: Enc::Utf8,
            eol: if cfg!(windows) { Eol::CrLf } else { Eol::Lf },
            mtime: None,
            mode,
            live: None,
            conflict: false,
            missing: false,
            edited: Instant::now(),
            backed: 0,
            headings: (0, vec![]),
            stats: (0, 0, 0),
            sync: -1.0,
            read_only: false,
            lang: None,
            seq: 0,
            rich: Default::default(),
        }
    }
    pub fn open(uid: u64, p: &Path, mode: Mode) -> io::Result<Doc> {
        let meta = std::fs::metadata(p)?;
        if meta.len() > 200 << 20 {
            return Err(io::Error::other(tr("the file is larger than 200 MB")));
        }
        let b = std::fs::read(p)?;
        if textfile::is_binary(&b) {
            return Err(io::Error::other(tr("not a text file")));
        }
        let (text, enc) = textfile::decode(&b);
        let (text, eol) = textfile::normalize_eol(text);
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let md = assets::is_markdown(p);
        let mut d = Doc::new(uid, &name, &text, if md { mode } else { Mode::Source });
        d.path = Some(p.to_path_buf());
        d.enc = enc;
        d.eol = eol;
        d.mtime = mtime(p);
        Ok(d)
    }
    pub fn lang(&self) -> Option<&'static crate::lang::Lang> {
        self.lang.or_else(|| match &self.path {
            Some(p) => crate::lang::by_path(p),
            None => crate::lang::by_id("md"),
        })
    }
    pub fn is_md(&self) -> bool {
        self.lang().map(|l| l.id == "md").unwrap_or(false)
    }
    pub fn save(&mut self) -> io::Result<()> {
        let Some(p) = self.path.clone() else { return Err(io::Error::other(tr("it has no name yet"))) };
        textfile::save(&p, &self.buf.text(), self.enc, self.eol)?;
        self.mtime = mtime(&p);
        self.buf.mark_saved();
        self.conflict = false;
        self.missing = false;
        Ok(())
    }
    pub fn reload(&mut self) -> io::Result<()> {
        let Some(p) = self.path.clone() else { return Ok(()) };
        let (t, e, l) = textfile::load(&p)?;
        self.enc = e;
        self.eol = l;
        self.live = None;
        self.buf.set_text(&t);
        self.buf.mark_saved();
        self.mtime = mtime(&p);
        self.conflict = false;
        Ok(())
    }
    /// Baca ulang dari disk memakai encoding pilihan.
    pub fn reopen_as(&mut self, e: Enc) -> io::Result<()> {
        let Some(p) = self.path.clone() else { return Err(io::Error::other(tr("it has no name yet"))) };
        let b = std::fs::read(&p)?;
        let (t, eol) = textfile::normalize_eol(textfile::decode_as(&b, e));
        self.enc = e;
        self.eol = eol;
        self.live = None;
        self.rich.clear();
        self.buf.set_text(&t);
        self.buf.mark_saved();
        self.mtime = mtime(&p);
        Ok(())
    }
    /// Periksa perubahan di disk; true bila isi dimuat ulang.
    pub fn check_disk(&mut self) -> bool {
        let Some(p) = &self.path else { return false };
        let m = mtime(p);
        if m.is_none() {
            if !self.missing {
                self.missing = true;
                self.buf.mark_dirty();
            }
            return false;
        }
        self.missing = false;
        if m != self.mtime {
            if self.buf.dirty() {
                // tersentuh tapi isi sama bukan konflik
                let same = textfile::load(p).map(|x| x.0 == self.buf.text()).unwrap_or(false);
                self.mtime = m;
                if same {
                    self.buf.mark_saved();
                } else {
                    self.conflict = true;
                }
            } else {
                return self.reload().is_ok();
            }
        }
        false
    }
    pub fn dir(&self, ws: Option<&Path>) -> PathBuf {
        match &self.path {
            Some(p) => p.parent().unwrap_or(Path::new(".")).to_path_buf(),
            None => ws.map(|w| w.to_path_buf()).unwrap_or_else(|| std::env::current_dir().unwrap_or_default()),
        }
    }
    pub fn root(&self, ws: Option<&Path>) -> PathBuf {
        match &self.path {
            Some(p) => assets::project_root(p, ws),
            None => self.dir(ws),
        }
    }
    pub fn heads(&mut self) -> &[aim_core::repo::Heading] {
        if self.headings.0 != self.buf.rev {
            // dokumen besar: jangan hitung tiap ketikan
            if self.headings.0 == 0 || self.buf.len_bytes() < 300_000 || self.edited.elapsed().as_millis() > 700 {
                self.headings = (self.buf.rev, if self.is_md() { aim_core::repo::headings(&self.buf.text()) } else { vec![] });
            }
        }
        &self.headings.1
    }
    pub fn refresh_view(&mut self) {
        if self.view.rev != self.buf.rev && (self.view.rev == 0 || self.buf.len_bytes() < 400_000 || self.edited.elapsed().as_millis() > 400) {
            self.view.update(&self.buf.text(), self.buf.rev);
        }
    }
    /// (kata, karakter)
    pub fn counts(&mut self) -> (usize, usize) {
        if self.stats.0 != self.buf.rev && (self.stats.0 == 0 || self.buf.len_bytes() < 300_000 || self.edited.elapsed().as_millis() > 900) {
            let w = self.buf.lines.iter().map(|l| l.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric())).count()).sum();
            let c = self.buf.lines.iter().map(|l| l.chars().count()).sum::<usize>();
            self.stats = (self.buf.rev, w, c);
        }
        (self.stats.1, self.stats.2)
    }

    // ---------------- mode langsung

    pub fn live_block(&mut self, i: usize, at: Option<(String, usize)>) {
        self.seq += 1;
        let seq = self.seq;
        self.buf.break_group();
        if i >= self.view.tree.blocks.len() {
            // blok baru di akhir
            let e = self.buf.end();
            let last_empty = self.buf.lines[e.line].trim().is_empty();
            let prev_empty = e.line == 0 || self.buf.lines[e.line - 1].trim().is_empty();
            let line = if last_empty && prev_empty {
                e.line
            } else {
                let z = self.buf.replace(e, e, if last_empty { "\n" } else { "\n\n" });
                z.line
            };
            let t = self.buf.lines[line].clone();
            let caret = Some(t.chars().count());
            self.live = Some(Live { start: line, end: line, text: t, caret, seq });
            return;
        }
        let src = self.view.tree.blocks[i].src.clone();
        let a = self.buf.pos_of(src.start).line;
        let mut z = self.buf.pos_of(src.end.saturating_sub(1).max(src.start)).line;
        while z > a && self.buf.lines[z].trim().is_empty() {
            z -= 1;
        }
        let t = self.buf.lines[a..=z].join("\n");
        let caret = at.and_then(|(l, i)| find_caret(&t, &l, i)).unwrap_or_else(|| t.chars().count());
        self.live = Some(Live { start: a, end: z, text: t, caret: Some(caret), seq });
    }
    /// Urungkan/ulangi; pada mode langsung blok yang berubah dibuka kembali.
    pub fn undo_redo(&mut self, undo: bool) {
        let was = self.live.take().is_some();
        let ok = if undo { self.buf.undo() } else { self.buf.redo() };
        self.edited = Instant::now();
        if was {
            self.view.update(&self.buf.text(), self.buf.rev);
            let p = self.buf.clamp(self.buf.sel.cur);
            let i = self.view.block_at(self.buf.byte_offset(p));
            self.live_block(i, None);
            let _ = ok;
        }
    }
    /// Tulis isi blok langsung ke penyangga.
    pub fn live_apply(&mut self) {
        let Some(l) = &mut self.live else { return };
        let old = self.buf.lines[l.start..=l.end].join("\n");
        if old == l.text {
            return;
        }
        // hanya bagian yang berubah, agar langkah undo kecil dan kursornya tepat
        let mut pre = old.bytes().zip(l.text.bytes()).take_while(|(a, b)| a == b).count();
        while !old.is_char_boundary(pre) || !l.text.is_char_boundary(pre) {
            pre -= 1;
        }
        let max = old.len().min(l.text.len()) - pre;
        let mut suf = old.bytes().rev().zip(l.text.bytes().rev()).take(max).take_while(|(a, b)| a == b).count();
        while !old.is_char_boundary(old.len() - suf) || !l.text.is_char_boundary(l.text.len() - suf) {
            suf -= 1;
        }
        let base = self.buf.byte_offset(Pos::new(l.start, 0));
        let (a, z) = (self.buf.pos_of(base + pre), self.buf.pos_of(base + old.len() - suf));
        // kursor sebelum = awal ketikan berurutan, agar huruf beruntun tergabung
        self.buf.sel = crate::buffer::Sel::at(z);
        self.buf.begin();
        let e = self.buf.replace(a, z, &l.text[pre..l.text.len() - suf]);
        self.buf.sel = crate::buffer::Sel::at(e);
        self.buf.commit(true);
        l.end = l.start + l.text.matches('\n').count();
        self.edited = Instant::now();
    }
    /// Blok yang ditutupi editor langsung.
    pub fn live_range(&self) -> Option<std::ops::Range<usize>> {
        let l = self.live.as_ref()?;
        if l.end >= self.buf.lines.len() {
            return None;
        }
        let a = self.buf.byte_offset(Pos::new(l.start, 0));
        let z = self.buf.byte_offset(Pos::new(l.end, self.buf.lines[l.end].len()));
        let b = &self.view.tree.blocks;
        let i = b.partition_point(|k| k.src.end <= a);
        let j = b.partition_point(|k| k.src.start < z);
        Some(i..j.max(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caret() {
        let src = "Paragraf dengan **tebal** dan [tautan](https://x.y/z) akhir.";
        let lab = "Paragraf dengan tebal dan tautan akhir.";
        let f = |at: usize| find_caret(src, lab, at).map(|p| src.chars().take(p).collect::<String>());
        assert_eq!(f(0).unwrap(), "");
        assert_eq!(f(8).unwrap(), "Paragraf");
        assert_eq!(f(18).unwrap(), "Paragraf dengan **te");
        assert_eq!(f(26 + 3).unwrap(), "Paragraf dengan **tebal** dan [tau");
        assert_eq!(f(39).unwrap(), src);
        assert_eq!(find_caret("- satu\n- dua kata", "dua kata", 4), Some(13));
        assert_eq!(find_caret("x", "tidak ada", 2), None);
    }
    #[test]
    fn live_flow() {
        let mut d = Doc::new(1, "t", "# A\n\nsatu\n\ndua\n", Mode::Live);
        d.refresh_view();
        d.live_block(1, None);
        assert_eq!(d.live.as_ref().unwrap().text, "satu");
        d.live.as_mut().unwrap().text = "satu\n\nbaru".into();
        d.live_apply();
        assert_eq!(d.buf.text(), "# A\n\nsatu\n\nbaru\n\ndua\n");
        d.refresh_view();
        assert_eq!(d.live_range(), Some(1..3));
        d.undo_redo(true);
        assert_eq!(d.buf.text(), "# A\n\nsatu\n\ndua\n");
        assert!(d.live.is_some());
        // ketikan beruntun satu langkah, blok lain langkah lain
        let mut f = Doc::new(3, "f", "satu\n\ndua", Mode::Live);
        f.refresh_view();
        for (i, w) in [(0, "satu"), (1, "dua")] {
            f.live_block(i, None);
            for n in 1..=3 {
                f.live.as_mut().unwrap().text = format!("{w}{}", "é".repeat(n));
                f.live_apply();
            }
            f.refresh_view();
        }
        assert_eq!(f.buf.text(), "satuééé\n\nduaééé");
        f.undo_redo(true);
        assert_eq!(f.buf.text(), "satuééé\n\ndua");
        f.undo_redo(true);
        assert_eq!(f.buf.text(), "satu\n\ndua");
        f.undo_redo(false);
        assert_eq!(f.buf.text(), "satuééé\n\ndua");
        let mut e = Doc::new(2, "k", "", Mode::Live);
        e.refresh_view();
        e.live_block(usize::MAX, None);
        assert!(!e.buf.dirty());
    }
}
