//! Penyangga teks berbasis baris dengan undo/redo dan cache jumlah baris visual.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Pos {
    pub line: usize,
    /// offset byte dalam baris
    pub col: usize,
}
impl Pos {
    pub fn new(line: usize, col: usize) -> Pos {
        Pos { line, col }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sel {
    pub anchor: Pos,
    pub cur: Pos,
}
impl Sel {
    pub fn at(p: Pos) -> Sel {
        Sel { anchor: p, cur: p }
    }
    pub fn range(&self) -> (Pos, Pos) {
        if self.anchor <= self.cur { (self.anchor, self.cur) } else { (self.cur, self.anchor) }
    }
    pub fn is_empty(&self) -> bool {
        self.anchor == self.cur
    }
}

#[derive(Clone)]
struct Edit {
    start: Pos,
    removed: String,
    inserted: String,
}
#[derive(Clone)]
struct Group {
    edits: Vec<Edit>,
    before: Sel,
    after: Sel,
    time: Instant,
    typing: bool,
}

pub struct Buffer {
    pub lines: Vec<String>,
    pub sel: Sel,
    /// seleksi tambahan (multi-kursor / mode kolom)
    pub multi: Vec<Sel>,
    pub marks: std::collections::BTreeSet<usize>,
    /// bertambah tiap perubahan isi
    pub rev: u64,
    undo: Vec<Group>,
    redo: Vec<Group>,
    open: Option<(Sel, Vec<Edit>)>,
    /// penanda posisi tersimpan: Some(panjang undo) bila masih terjangkau
    saved: Option<usize>,
    // cache tata letak
    rows: Vec<u32>,
    cum: Vec<u32>,
    cum_ok: bool,
    wrap: usize,
}

pub const TAB: usize = 4;

/// Lebar tampilan karakter dalam sel monospasi.
pub fn cw(c: char) -> usize {
    let u = c as u32;
    match u {
        0x300..=0x36F | 0x200B..=0x200F | 0xFE00..=0xFE0F => 0,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// Offset byte awal tiap baris visual. `cols` 0 = tanpa lipat.
pub fn wrap_line(s: &str, cols: usize) -> Vec<usize> {
    let mut v = vec![0];
    if cols == 0 || s.len() <= cols && !s.contains('\t') && s.is_ascii() {
        return v;
    }
    let (mut x, mut start_x, mut brk) = (0usize, 0usize, None::<(usize, usize)>);
    let mut row_start = 0;
    for (i, c) in s.char_indices() {
        let w = if c == '\t' { TAB - (x - start_x) % TAB } else { cw(c) };
        if x - start_x + w > cols && i > row_start {
            let (b, bx) = match brk {
                Some((b, bx)) if b > row_start => (b, bx),
                _ => (i, x),
            };
            v.push(b);
            row_start = b;
            start_x = bx;
            brk = None;
        }
        x += w;
        if c == ' ' || c == '\t' || c == '-' || cw(c) == 2 {
            brk = Some((i + c.len_utf8(), x));
        }
    }
    v
}

impl Buffer {
    pub fn new(text: &str) -> Buffer {
        let lines: Vec<String> = text.split('\n').map(String::from).collect();
        Buffer { multi: vec![], marks: Default::default(), rows: vec![], cum: vec![], cum_ok: false, wrap: usize::MAX, lines, sel: Sel::default(), rev: 1, undo: vec![], redo: vec![], open: None, saved: Some(0) }
    }
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
    pub fn len_bytes(&self) -> usize {
        self.lines.iter().map(|l| l.len() + 1).sum::<usize>() - 1
    }
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.undo.len())
    }
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.undo.len());
        // ketikan berikutnya harus jadi grup baru
        if let Some(g) = self.undo.last_mut() {
            g.typing = false;
        }
    }
    /// Ketikan berikutnya menjadi langkah undo tersendiri.
    pub fn break_group(&mut self) {
        if let Some(g) = self.undo.last_mut() {
            g.typing = false;
        }
    }
    pub fn mark_dirty(&mut self) {
        self.saved = None;
    }

    pub fn clamp(&self, p: Pos) -> Pos {
        let line = p.line.min(self.lines.len() - 1);
        let l = &self.lines[line];
        let mut col = p.col.min(l.len());
        while !l.is_char_boundary(col) {
            col -= 1;
        }
        Pos { line, col }
    }
    pub fn end(&self) -> Pos {
        let l = self.lines.len() - 1;
        Pos::new(l, self.lines[l].len())
    }
    pub fn slice(&self, a: Pos, b: Pos) -> String {
        if a.line == b.line {
            return self.lines[a.line][a.col..b.col].to_string();
        }
        let mut s = self.lines[a.line][a.col..].to_string();
        for l in &self.lines[a.line + 1..b.line] {
            s.push('\n');
            s += l;
        }
        s.push('\n');
        s += &self.lines[b.line][..b.col];
        s
    }
    pub fn selected(&self) -> String {
        let (a, b) = self.sel.range();
        self.slice(a, b)
    }

    /// Posisi akhir setelah `text` disisipkan di `p`.
    fn after(p: Pos, text: &str) -> Pos {
        match text.rfind('\n') {
            None => Pos::new(p.line, p.col + text.len()),
            Some(i) => Pos::new(p.line + text.matches('\n').count(), text.len() - i - 1),
        }
    }

    fn raw(&mut self, a: Pos, b: Pos, text: &str) -> String {
        let removed = self.slice(a, b);
        let tail = self.lines[b.line][b.col..].to_string();
        if a.line == b.line && !text.contains('\n') {
            self.lines[a.line].replace_range(a.col..b.col, text);
            if let Some(r) = self.rows.get_mut(a.line) {
                let n = wrap_line(&self.lines[a.line], self.wrap).len() as u32;
                if *r != n {
                    *r = n;
                    self.cum_ok = false;
                }
            }
        } else {
            let mut new: Vec<String> = text.split('\n').map(String::from).collect();
            new[0].insert_str(0, &self.lines[a.line][..a.col]);
            new.last_mut().unwrap().push_str(&tail);
            if !self.rows.is_empty() {
                let r: Vec<u32> = new.iter().map(|l| wrap_line(l, self.wrap).len() as u32).collect();
                self.rows.splice(a.line..=b.line, r);
                self.cum_ok = false;
            }
            // bookmark mengikuti barisnya
            let delta = new.len() as isize - (b.line - a.line + 1) as isize;
            if delta != 0 && !self.marks.is_empty() {
                self.marks = self.marks.iter().filter(|m| **m <= a.line || **m > b.line).map(|m| if *m > a.line { (*m as isize + delta).max(0) as usize } else { *m }).collect();
            }
            self.lines.splice(a.line..=b.line, new);
        }
        self.rev += 1;
        removed
    }

    /// Ganti rentang, catat undo. Mengembalikan posisi akhir sisipan.
    pub fn replace(&mut self, a: Pos, b: Pos, text: &str) -> Pos {
        let own = self.open.is_none();
        if own {
            self.begin();
        }
        let removed = self.raw(a, b, text);
        self.open.as_mut().unwrap().1.push(Edit { start: a, removed, inserted: text.to_string() });
        let e = Self::after(a, text);
        if own {
            self.sel = Sel::at(e);
            self.commit(false);
        }
        e
    }
    pub fn begin(&mut self) {
        if self.open.is_none() {
            self.open = Some((self.sel, vec![]));
        }
    }
    pub fn commit(&mut self, typing: bool) {
        let Some((before, edits)) = self.open.take() else { return };
        if edits.is_empty() {
            return;
        }
        let now = Instant::now();
        let saved_here = self.saved == Some(self.undo.len());
        if self.saved.map(|s| s > self.undo.len()).unwrap_or(false) {
            self.saved = None;
        }
        self.redo.clear();
        if let Some(g) = self.undo.last_mut() {
            // gabung ketikan beruntun
            let space = edits[0].inserted.starts_with([' ', '\n']);
            if typing && g.typing && !space && !saved_here && before == g.after && now - g.time < Duration::from_millis(1200) {
                g.edits.extend(edits);
                g.after = self.sel;
                g.time = now;
                return;
            }
        }
        self.undo.push(Group { edits, before, after: self.sel, time: now, typing });
        if self.undo.len() > 2000 {
            self.undo.remove(0);
            self.saved = self.saved.and_then(|s| s.checked_sub(1));
        }
    }
    /// Ganti seleksi dengan teks.
    pub fn insert(&mut self, text: &str, typing: bool) {
        self.begin();
        let (a, b) = self.sel.range();
        let e = self.replace(a, b, text);
        self.sel = Sel::at(e);
        self.commit(typing);
    }
    pub fn undo(&mut self) -> bool {
        self.multi.clear();
        let Some(g) = self.undo.pop() else { return false };
        for e in g.edits.iter().rev() {
            let end = Self::after(e.start, &e.inserted);
            self.raw(e.start, end, &e.removed);
        }
        self.sel = g.before;
        self.redo.push(Group { typing: false, ..g });
        true
    }
    pub fn redo(&mut self) -> bool {
        self.multi.clear();
        let Some(g) = self.redo.pop() else { return false };
        for e in &g.edits {
            let end = Self::after(e.start, &e.removed);
            self.raw(e.start, end, &e.inserted);
        }
        self.sel = g.after;
        self.undo.push(g);
        true
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// Ganti seluruh isi sebagai satu langkah undo, kursor dipertahankan sebisanya.
    pub fn set_text(&mut self, t: &str) {
        // batasi ke bagian yang berubah agar undo dan kursor tetap masuk akal
        let new: Vec<&str> = t.split('\n').collect();
        let pre = self.lines.iter().zip(&new).take_while(|(a, b)| a.as_str() == **b).count();
        let max = self.lines.len().min(new.len()) - pre.min(self.lines.len().min(new.len()));
        let suf = self.lines.iter().rev().zip(new.iter().rev()).take(max).take_while(|(a, b)| a.as_str() == **b).count();
        let (oe, ne) = (self.lines.len() - suf, new.len() - suf);
        if pre == oe && pre == ne {
            return;
        }
        let keep = self.sel;
        self.begin();
        if pre < oe && pre < ne {
            let b = Pos::new(oe - 1, self.lines[oe - 1].len());
            self.replace(Pos::new(pre, 0), b, &new[pre..ne].join("\n"));
        } else {
            // salah satu sisi kosong: ganti penuh
            let e = self.end();
            self.replace(Pos::default(), e, t);
        }
        self.sel = Sel { anchor: self.clamp(keep.anchor), cur: self.clamp(keep.cur) };
        self.commit(false);
    }

    // ---------------- multi-kursor

    /// Semua seleksi (utama + tambahan) urut posisi, tanpa tumpang tindih.
    pub fn sels(&self) -> Vec<Sel> {
        let mut v: Vec<Sel> = self.multi.clone();
        v.push(self.sel);
        v.sort_by_key(|s| s.range());
        v.dedup();
        let mut o: Vec<Sel> = Vec::new();
        for s in v {
            match o.last() {
                Some(l) if s.range().0 < l.range().1 => {}
                _ => o.push(s),
            }
        }
        o
    }
    fn set_sels(&mut self, mut v: Vec<Sel>) {
        if let Some(l) = v.pop() {
            self.sel = l;
        }
        self.multi = v;
    }
    /// Terapkan f(buffer, seleksi ke-i) -> (awal, akhir, teks) pada semua kursor.
    pub fn each(&mut self, typing: bool, f: impl Fn(&Buffer, Sel, usize) -> (Pos, Pos, String)) {
        let v = self.sels();
        let plan: Vec<(Pos, Pos, String)> = v.iter().enumerate().map(|(i, s)| f(self, *s, i)).collect();
        self.begin();
        let mut out: Vec<Pos> = Vec::new();
        // dari bawah ke atas agar posisi di atas tetap sah
        for (a, b, t) in plan.iter().rev() {
            let removed_lines = b.line - a.line;
            let e = self.replace(*a, *b, t);
            for p in out.iter_mut() {
                // kursor di bawah bergeser
                if p.line == b.line {
                    *p = if e.line == b.line && removed_lines == 0 { Pos::new(p.line, p.col - (b.col - a.col) + (e.col - a.col)) } else { Pos::new(e.line + p.line - b.line, if p.line == b.line { p.col - b.col + e.col } else { p.col }) };
                } else {
                    p.line = p.line + (e.line - a.line) - removed_lines;
                }
            }
            out.push(e);
        }
        out.reverse();
        let v = out.into_iter().map(Sel::at).collect();
        self.set_sels(v);
        self.commit(typing);
    }
    /// Ubah semua seleksi tanpa menyunting.
    pub fn map_sels(&mut self, f: impl Fn(&Buffer, Sel) -> Sel) {
        let v: Vec<Sel> = self.sels().into_iter().map(|s| f(self, s)).collect();
        self.set_sels(v);
    }
    /// Pilih kemunculan berikutnya dari teks terseleksi. false bila tidak ada lagi.
    pub fn select_next(&mut self) -> bool {
        if self.sel.is_empty() {
            let (a, b) = self.word_at(self.sel.cur);
            if a == b {
                return false;
            }
            self.sel = Sel { anchor: a, cur: b };
            return true;
        }
        let t = self.selected();
        if t.contains('\n') {
            return false;
        }
        let from = self.sel.range().1;
        let all = self.sels();
        let n = self.lines.len();
        for k in 0..=n {
            let line = (from.line + k) % n;
            let start = if k == 0 { from.col } else { 0 };
            let mut at = start;
            while let Some(i) = self.lines[line].get(at..).and_then(|s| s.find(&t)) {
                let s = Sel { anchor: Pos::new(line, at + i), cur: Pos::new(line, at + i + t.len()) };
                if !all.iter().any(|x| x.range() == s.range()) {
                    self.multi.push(self.sel);
                    self.sel = s;
                    return true;
                }
                at += i + t.len();
            }
        }
        false
    }
    pub fn select_all_same(&mut self) -> usize {
        let mut n = 0;
        while n < 5000 && self.select_next() {
            n += 1;
        }
        self.multi.len() + 1
    }

    // ---------------- gerak

    pub fn left(&self, p: Pos) -> Pos {
        if p.col > 0 {
            let l = &self.lines[p.line][..p.col];
            return Pos::new(p.line, p.col - l.chars().next_back().unwrap().len_utf8());
        }
        if p.line > 0 { Pos::new(p.line - 1, self.lines[p.line - 1].len()) } else { p }
    }
    pub fn right(&self, p: Pos) -> Pos {
        let l = &self.lines[p.line];
        if p.col < l.len() {
            return Pos::new(p.line, p.col + l[p.col..].chars().next().unwrap().len_utf8());
        }
        if p.line + 1 < self.lines.len() { Pos::new(p.line + 1, 0) } else { p }
    }
    fn class(c: char) -> u8 {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || c == '_' {
            1
        } else {
            2
        }
    }
    pub fn word_left(&self, mut p: Pos) -> Pos {
        if p.col == 0 {
            return self.left(p);
        }
        let l = &self.lines[p.line];
        let ch = |col: usize| l[..col].chars().next_back();
        while p.col > 0 && ch(p.col).map(Self::class) == Some(0) {
            p = self.left(p);
        }
        if p.col > 0 {
            let k = ch(p.col).map(Self::class);
            while p.col > 0 && ch(p.col).map(Self::class) == k {
                p = self.left(p);
            }
        }
        p
    }
    pub fn word_right(&self, mut p: Pos) -> Pos {
        let l = &self.lines[p.line];
        if p.col >= l.len() {
            return self.right(p);
        }
        let ch = |col: usize| l[col..].chars().next().map(Self::class);
        let k = ch(p.col);
        while p.col < l.len() && ch(p.col) == k {
            p = self.right(p);
        }
        while p.col < l.len() && ch(p.col) == Some(0) {
            p = self.right(p);
        }
        p
    }
    pub fn word_at(&self, p: Pos) -> (Pos, Pos) {
        let l = &self.lines[p.line];
        let cl = |c: char| Self::class(c);
        let at = l[p.col..].chars().next().or_else(|| l[..p.col].chars().next_back());
        let Some(k) = at.map(cl) else { return (p, p) };
        let mut a = p.col;
        let mut b = p.col;
        for c in l[..p.col].chars().rev().take_while(|c| cl(*c) == k) {
            a -= c.len_utf8();
        }
        for c in l[p.col..].chars().take_while(|c| cl(*c) == k) {
            b += c.len_utf8();
        }
        (Pos::new(p.line, a), Pos::new(p.line, b))
    }

    // ---------------- cache baris visual

    pub fn set_wrap(&mut self, cols: usize) {
        if self.wrap != cols || self.rows.len() != self.lines.len() {
            self.wrap = cols;
            self.rows = self.lines.iter().map(|l| wrap_line(l, cols).len() as u32).collect();
            self.cum_ok = false;
        }
    }
    pub fn wrap_cols(&self) -> usize {
        self.wrap
    }
    fn ensure(&mut self) {
        if !self.cum_ok {
            self.cum.clear();
            self.cum.reserve(self.rows.len() + 1);
            let mut s = 0;
            self.cum.push(0);
            for r in &self.rows {
                s += r;
                self.cum.push(s);
            }
            self.cum_ok = true;
        }
    }
    pub fn total_rows(&mut self) -> usize {
        self.ensure();
        *self.cum.last().unwrap_or(&1) as usize
    }
    /// baris visual pertama dari baris logis
    pub fn row_of_line(&mut self, line: usize) -> usize {
        self.ensure();
        self.cum[line.min(self.cum.len() - 1)] as usize
    }
    /// (baris logis, indeks sub-baris)
    pub fn line_of_row(&mut self, row: usize) -> (usize, usize) {
        self.ensure();
        let i = self.cum.partition_point(|c| *c as usize <= row).saturating_sub(1).min(self.lines.len() - 1);
        (i, row - (self.cum[i] as usize).min(row))
    }

    // ---------------- cari

    pub fn byte_offset(&self, p: Pos) -> usize {
        self.lines[..p.line].iter().map(|l| l.len() + 1).sum::<usize>() + p.col
    }
    pub fn pos_of(&self, mut off: usize) -> Pos {
        for (i, l) in self.lines.iter().enumerate() {
            if off <= l.len() {
                return self.clamp(Pos::new(i, off));
            }
            off -= l.len() + 1;
        }
        self.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_undo_redo() {
        let mut b = Buffer::new("satu\ndua\ntiga");
        b.set_wrap(80);
        b.sel = Sel { anchor: Pos::new(0, 2), cur: Pos::new(2, 2) };
        b.insert("X\nY", false);
        assert_eq!(b.text(), "saX\nYga");
        assert_eq!(b.total_rows(), 2);
        assert!(b.dirty());
        b.undo();
        assert_eq!(b.text(), "satu\ndua\ntiga");
        assert_eq!(b.total_rows(), 3);
        assert!(!b.dirty());
        b.redo();
        assert_eq!(b.text(), "saX\nYga");
        for c in ["a", "b", "c"] {
            b.insert(c, true);
        }
        b.undo();
        assert_eq!(b.text(), "saX\nYga", "ketikan beruntun satu langkah");
        b.mark_saved();
        b.insert("z", true);
        b.undo();
        assert!(!b.dirty());
        b.undo();
        assert!(b.dirty());
        b.insert("q", false);
        assert!(b.dirty());
    }
    #[test]
    fn wrapping() {
        assert_eq!(wrap_line("halo dunia besar", 6), [0, 5, 11]);
        assert_eq!(wrap_line("abcdefghij", 4), [0, 4, 8]);
        assert_eq!(wrap_line("日本語テスト", 4), [0, 6, 12]);
        assert_eq!(wrap_line("x", 0), [0]);
        let mut b = Buffer::new("halo dunia besar\nx");
        b.set_wrap(6);
        assert_eq!(b.total_rows(), 4);
        assert_eq!(b.line_of_row(2), (0, 2));
        assert_eq!(b.line_of_row(3), (1, 0));
        assert_eq!(b.row_of_line(1), 3);
    }
    #[test]
    fn set_text_min() {
        for (a, c) in [("a\nb\nc", "a\nX\nc"), ("a\nb", "a\nb\nc"), ("a\nb\nc", "a\nc"), ("", "x"), ("x", ""), ("a\na", "a\na\na")] {
            let mut b = Buffer::new(a);
            b.set_text(c);
            assert_eq!(b.text(), c);
            b.undo();
            assert_eq!(b.text(), a);
        }
    }
    #[test]
    fn words() {
        let b = Buffer::new("halo, dunia_x é");
        assert_eq!(b.word_right(Pos::new(0, 0)).col, 4);
        assert_eq!(b.word_left(Pos::new(0, 13)).col, 6);
        assert_eq!(b.word_at(Pos::new(0, 8)), (Pos::new(0, 6), Pos::new(0, 13)));
        assert_eq!(b.pos_of(b.byte_offset(Pos::new(0, 5))), Pos::new(0, 5));
    }
    #[test]
    fn multi_cursor() {
        let mut b = Buffer::new("satu dua\nsatu tiga\nx satu");
        b.sel = Sel { anchor: Pos::new(0, 0), cur: Pos::new(0, 4) };
        assert_eq!(b.select_all_same(), 3);
        b.each(true, |_, s, _| (s.range().0, s.range().1, "AB".into()));
        assert_eq!(b.text(), "AB dua\nAB tiga\nx AB");
        b.each(true, |_, s, _| (s.range().0, s.range().1, "\n".into()));
        assert_eq!(b.text(), "AB\n dua\nAB\n tiga\nx AB\n");
        assert_eq!(b.sels().iter().map(|s| s.cur).collect::<Vec<_>>(), [Pos::new(1, 0), Pos::new(3, 0), Pos::new(5, 0)]);
        b.undo();
        b.undo();
        assert_eq!(b.text(), "satu dua\nsatu tiga\nx satu");
        // beberapa kursor pada satu baris
        let mut b = Buffer::new("a,b,c");
        b.sel = Sel::at(Pos::new(0, 1));
        b.multi = vec![Sel::at(Pos::new(0, 3)), Sel::at(Pos::new(0, 5))];
        b.each(true, |_, s, _| (s.cur, s.cur, "XY".into()));
        assert_eq!(b.text(), "aXY,bXY,cXY");
        b.each(true, |_, s, i| (s.cur, s.cur, i.to_string()));
        assert_eq!(b.text(), "aXY0,bXY1,cXY2");
        // bookmark
        let mut b = Buffer::new("a\nb\nc");
        b.set_wrap(80);
        b.marks.insert(2);
        b.sel = Sel::at(Pos::new(0, 1));
        b.insert("\nbaru", false);
        assert!(b.marks.contains(&3));
    }
}
