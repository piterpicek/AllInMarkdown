//! Mode Editor (WYSIWYG): teks disunting dalam bentuk jadi. Sumber Markdown tetap acuan;
//! hanya potongan yang disunting yang ditulis ulang, dan hasilnya diurai balik untuk
//! memastikan tampilannya sama.
use crate::{
    buffer::{Pos, Sel},
    doc::Doc,
    md::{self, Block, Inl, Kind, Tree},
    ops, theme,
};
use eframe::egui::{self, text::LayoutJob, Align, Color32, Event, Galley, Key, Pos2, Rect, Stroke, TextFormat};
use std::{ops::Range, rc::Rc, sync::Arc, time::Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Lk {
    pub url: String,
    pub title: String,
    pub auto: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum G {
    C(char),
    Br,
    Atom { show: String, raw: String },
    Img { raw: String, alt: String },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub g: G,
    pub st: u8,
    pub link: Option<Rc<Lk>>,
}
impl Cell {
    fn ch(c: char) -> Cell {
        Cell { g: G::C(c), st: 0, link: None }
    }
    fn blank(&self) -> bool {
        matches!(self.g, G::C(c) if c.is_whitespace())
    }
    fn word(&self) -> bool {
        matches!(self.g, G::C(c) if c.is_alphanumeric() || c == '_')
    }
    fn show(&self) -> String {
        match &self.g {
            G::C(c) => c.to_string(),
            G::Br => "\n".into(),
            G::Atom { show, .. } => show.clone(),
            G::Img { alt, .. } => format!("🖼{alt}"),
        }
    }
    pub fn len(&self) -> usize {
        match &self.g {
            G::C(_) | G::Br => 1,
            G::Atom { show, .. } => show.chars().count(),
            G::Img { alt, .. } => alt.chars().count() + 1,
        }
    }
}

pub fn cells(t: &Tree, v: &[Inl]) -> Vec<Cell> {
    let lk = |l: &Option<usize>| l.map(|i| Rc::new(Lk { url: t.links[i].clone(), title: t.meta[i].0.clone(), auto: t.meta[i].1 }));
    let mut o = Vec::new();
    for i in v {
        match i {
            Inl::Text { s, st, link } => {
                let l = lk(link);
                o.extend(s.chars().map(|c| Cell { g: G::C(c), st: *st, link: l.clone() }));
            }
            Inl::Br => o.push(Cell { g: G::Br, st: 0, link: None }),
            Inl::Atom { show, raw, st, link } => o.push(Cell { g: G::Atom { show: show.clone(), raw: raw.clone() }, st: *st, link: if raw.starts_with("[^") { None } else { lk(link) } }),
            Inl::Img { alt, raw, link, .. } => o.push(Cell { g: G::Img { raw: raw.clone(), alt: alt.clone() }, st: 0, link: lk(link) }),
        }
    }
    o
}
pub fn code_cells(s: &str) -> Vec<Cell> {
    s.strip_suffix('\n').unwrap_or(s).chars().map(|c| if c == '\n' { Cell { g: G::Br, st: 0, link: None } } else { Cell::ch(c) }).collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LK {
    Para,
    Head(u8),
    Cell,
    Code,
    /// butir daftar tanpa isi
    Empty,
}

#[derive(Clone, Debug)]
pub struct Leaf {
    pub inner: Range<usize>,
    pub kind: LK,
    pub top: usize,
    pub cells: Vec<Cell>,
    pub item: Option<Range<usize>>,
}

/// Semua potongan teks yang bisa disunting, urut dokumen.
pub fn leaves(t: &Tree, text: &str) -> Vec<Leaf> {
    fn go(t: &Tree, text: &str, b: &Block, top: usize, item: Option<&Range<usize>>, o: &mut Vec<Leaf>) {
        let mut push = |inner: &Range<usize>, kind, v: &[Inl]| {
            let has_img = v.iter().any(|i| matches!(i, Inl::Img { .. }));
            // paragraf berisi gambar saja adalah objek
            let only_img = has_img && v.iter().all(|i| matches!(i, Inl::Img { .. } | Inl::Br) || matches!(i, Inl::Text { s, .. } if s.trim().is_empty()));
            if !only_img && inner.start <= inner.end && inner.end <= text.len() {
                o.push(Leaf { inner: inner.clone(), kind, top, cells: cells(t, v), item: item.cloned() });
            }
        };
        match (&b.kind, &b.inner) {
            (Kind::Para(v, _), Some(r)) => push(r, LK::Para, v),
            (Kind::Heading(l, v, _), Some(r)) => push(r, LK::Head(*l), v),
            (Kind::Code(..), Some(r)) => o.push(Leaf { inner: r.clone(), kind: LK::Code, top, cells: code_cells(&text[r.clone()]), item: None }),
            (Kind::Table { head, rows, at, .. }, _) => {
                for (k, row) in at.iter().enumerate() {
                    for (c, r) in row.iter().enumerate() {
                        let e: Vec<Inl> = vec![];
                        let v = if k == 0 { head.get(c) } else { rows.get(k - 1).and_then(|x| x.get(c)) };
                        push(r, LK::Cell, v.unwrap_or(&e));
                    }
                }
            }
            (Kind::Quote(_, v) | Kind::Details(_, v, _) | Kind::Foot(_, v), _) => v.iter().for_each(|k| go(t, text, k, top, item, o)),
            (Kind::List { items, .. }, _) => {
                for it in items {
                    if let Some(at) = it.bare(text) {
                        o.push(Leaf { inner: at..at, kind: LK::Empty, top, cells: vec![], item: Some(it.src.clone()) });
                    }
                    it.blocks.iter().for_each(|k| go(t, text, k, top, Some(&it.src), o));
                }
            }
            _ => {}
        }
    }
    let mut o = Vec::new();
    for (i, b) in t.blocks.iter().enumerate() {
        go(t, text, b, i, None, &mut o);
    }
    o.sort_by_key(|l| l.inner.start);
    o
}

// ---------------------------------------------------------------- tulis Markdown

const WRAP: [(u8, &str, &str, &str, &str); 7] = [
    (md::BOLD, "**", "**", "<b>", "</b>"),
    (md::ITALIC, "*", "*", "<i>", "</i>"),
    (md::STRIKE, "~~", "~~", "<s>", "</s>"),
    (md::UNDER, "<u>", "</u>", "<u>", "</u>"),
    (md::SUB, "<sub>", "</sub>", "<sub>", "</sub>"),
    (md::SUP, "<sup>", "</sup>", "<sup>", "</sup>"),
    (md::KBD, "<kbd>", "</kbd>", "<kbd>", "</kbd>"),
];

fn esc(out: &mut String, cs: &[Cell], i: usize, c: char, table: bool) {
    let at = |k: usize| cs.get(k).and_then(|x| if let G::C(c) = x.g { Some(c) } else { None });
    let prev = i.checked_sub(1).and_then(at);
    let next = at(i + 1);
    let al = |x: Option<char>| x.map(|c| c.is_alphanumeric()).unwrap_or(false);
    let many = |k: char| cs.iter().filter(|x| x.g == G::C(k)).count() > 1;
    let e = match c {
        '`' | '*' => true,
        '\\' => next.map(|n| n.is_ascii_punctuation()).unwrap_or(true),
        '_' => !(al(prev) && al(next)),
        '[' => cs[i..].iter().any(|x| x.g == G::C(']')),
        '<' => next.map(|n| n.is_ascii_alphabetic() || matches!(n, '/' | '!' | '?')).unwrap_or(false),
        '&' => al(next) || next == Some('#'),
        '~' | '$' => many(c),
        '|' => table,
        '!' => next == Some('['),
        _ => false,
    };
    if e {
        out.push('\\');
    }
    out.push(c);
}

/// Awal baris yang bisa terbaca sebagai penanda blok.
fn esc_start(s: String) -> String {
    let t = s.trim_start();
    let b = t.as_bytes();
    if b.is_empty() {
        return s;
    }
    let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if d > 0 && d < 10 && matches!(b.get(d), Some(b'.' | b')')) && matches!(b.get(d + 1), None | Some(b' ')) {
        return format!("{}\\{}", &t[..d], &t[d..]);
    }
    let h = t.chars().take_while(|c| *c == '#').count();
    let block = (1..=6).contains(&h) && matches!(b.get(h), None | Some(b' ')) || b[0] == b'>' || matches!(b[0], b'-' | b'+') && matches!(b.get(1), None | Some(b' ')) || matches!(b[0], b'-' | b'=') && t.trim().chars().all(|c| c == b[0] as char || c == ' ') || t.starts_with("~~~") || t.starts_with('|');
    if block { format!("\\{t}") } else { t.to_string() }
}

/// `br`: pemisah baris keras. `mode`: 0 `*`, 1 miring `_`, 2 miring HTML, 3 tebal HTML, 4 keduanya HTML.
fn ser(cs: &[Cell], kind: LK, br: &str, mode: u8) -> String {
    let mark = |b: u8, open: bool| -> &'static str {
        let w = WRAP.iter().find(|w| w.0 == b).unwrap();
        let html = mode == 4 || mode == 2 && b == md::ITALIC || mode == 3 && b == md::BOLD;
        match (html, open) {
            _ if mode == 1 && b == md::ITALIC => "_",
            (true, true) => w.3,
            (true, false) => w.4,
            (false, true) => w.1,
            (false, false) => w.2,
        }
    };
    if kind == LK::Code {
        let mut s: String = cs.iter().map(|c| c.show()).collect();
        s.push('\n');
        return s;
    }
    let table = kind == LK::Cell;
    let mut v = cs.to_vec();
    // penanda gaya tidak boleh menempel pada spasi
    for (bit, ..) in WRAP {
        let mut i = 0;
        while i < v.len() {
            if v[i].st & bit == 0 {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < v.len() && v[j].st & bit != 0 {
                j += 1;
            }
            let (mut a, mut z) = (i, j);
            while a < z && (v[a].blank() || v[a].g == G::Br) {
                v[a].st &= !bit;
                a += 1;
            }
            while z > a && (v[z - 1].blank() || v[z - 1].g == G::Br) {
                v[z - 1].st &= !bit;
                z -= 1;
            }
            i = j;
        }
    }
    #[derive(Clone, PartialEq)]
    enum M {
        Link(Rc<Lk>),
        St(u8),
    }
    let mut o = String::new();
    let mut open: Vec<M> = vec![];
    let close = |o: &mut String, m: &M| match m {
        M::Link(l) => {
            let u = if l.url.contains([' ', '(', ')', '<', '>']) { format!("<{}>", l.url.replace('<', "%3C").replace('>', "%3E")) } else { l.url.clone() };
            let t = if l.title.is_empty() { String::new() } else { format!(" \"{}\"", l.title.replace('"', "\\\"")) };
            o.push_str(&format!("]({u}{t})"));
        }
        M::St(b) => o.push_str(mark(*b, false)),
    };
    let mut i = 0;
    while i < v.len() {
        let c = &v[i];
        let code = c.st & md::CODE != 0 && matches!(c.g, G::C(_));
        let mut want: Vec<M> = vec![];
        if let Some(l) = c.link.as_ref().filter(|l| !l.auto) {
            want.push(M::Link(l.clone()));
        }
        want.extend(WRAP.iter().filter(|w| c.st & w.0 != 0).map(|w| M::St(w.0)));
        // pertahankan urutan yang sudah terbuka bila masih diperlukan
        let mut keep = 0;
        while keep < open.len() && want.contains(&open[keep]) {
            keep += 1;
        }
        while open.len() > keep {
            let m = open.pop().unwrap();
            close(&mut o, &m);
        }
        // gaya yang bertahan paling lama dibuka paling luar
        let mut new: Vec<M> = want.into_iter().filter(|m| !open.contains(m)).collect();
        let run = |m: &M| {
            v[i..]
                .iter()
                .take_while(|x| match m {
                    M::Link(l) => x.link.as_ref() == Some(l),
                    M::St(b) => x.st & b != 0,
                })
                .count()
        };
        new.sort_by_key(|m| (!matches!(m, M::Link(_)), std::cmp::Reverse(run(m))));
        for m in new {
            match &m {
                M::Link(_) => o.push('['),
                M::St(b) => o.push_str(mark(*b, true)),
            }
            open.push(m);
        }
        if code {
            let mut j = i;
            let mut s = String::new();
            while j < v.len() && v[j].st == c.st && v[j].link == c.link {
                let G::C(k) = v[j].g else { break };
                s.push(k);
                j += 1;
            }
            let mut n = 1;
            while s.contains(&"`".repeat(n)) {
                n += 1;
            }
            let t = "`".repeat(n);
            let pad = if s.starts_with('`') || s.ends_with('`') { " " } else { "" };
            let s = if table { s.replace('|', "\\|") } else { s };
            o.push_str(&format!("{t}{pad}{s}{pad}{t}"));
            i = j;
            continue;
        }
        match &c.g {
            G::C(k) if c.link.as_ref().map(|l| l.auto).unwrap_or(false) => o.push(*k),
            G::C(k) => esc(&mut o, &v, i, *k, table),
            G::Br => o.push_str(br),
            G::Atom { raw, .. } | G::Img { raw, .. } => o.push_str(raw),
        }
        i += 1;
    }
    while let Some(m) = open.pop() {
        close(&mut o, &m);
    }
    if kind == LK::Para || kind == LK::Empty {
        o = esc_start(o);
    }
    o
}

fn norm(v: &[Cell]) -> Vec<Cell> {
    let mut v: Vec<Cell> = v.to_vec();
    for c in &mut v {
        if c.link.as_ref().map(|l| l.auto).unwrap_or(false) {
            c.link = None;
        }
        // gaya pada spasi tidak terlihat
        if c.blank() || c.g == G::Br {
            c.st &= !(md::BOLD | md::ITALIC);
        }
    }
    while v.last().map(|c| c.blank()).unwrap_or(false) {
        v.pop();
    }
    while v.first().map(|c| c.blank()).unwrap_or(false) {
        v.remove(0);
    }
    v
}

/// Serialisasi yang diuji balik; bila penanda Markdown ambigu, pakai tag HTML.
pub fn to_md(cs: &[Cell], kind: LK, br: &str) -> String {
    if kind == LK::Code {
        return ser(cs, kind, br, 0);
    }
    let want = norm(cs);
    let ok = |s: &str| {
        let t = md::parse(&if matches!(kind, LK::Head(_)) { format!("# {s}") } else { s.to_string() });
        match t.blocks.first().map(|b| &b.kind) {
            None => want.is_empty(),
            Some(Kind::Para(v, _)) if t.blocks.len() == 1 => norm(&cells(&t, v)) == want,
            Some(Kind::Heading(_, v, _)) if t.blocks.len() == 1 && matches!(kind, LK::Head(_)) => norm(&cells(&t, v)) == want,
            _ => false,
        }
    };
    // pemisah baris diuji tanpa awalan wadah
    let test = |m: u8| ser(cs, kind, if br.contains('\n') { "\\\n" } else { br }, m);
    let m = (0..5).find(|m| ok(&test(*m))).unwrap_or(0);
    ser(cs, kind, br, m)
}

// ---------------------------------------------------------------- keadaan

#[derive(Clone)]
pub struct Geom {
    pub start: usize,
    pub pos: Pos2,
    pub rect: Rect,
    pub galley: Arc<Galley>,
    pub lens: Vec<usize>,
}
impl Geom {
    pub fn disp(&self, idx: usize) -> usize {
        self.lens.iter().take(idx).sum()
    }
    pub fn idx(&self, disp: usize) -> usize {
        let mut a = 0;
        for (i, l) in self.lens.iter().enumerate() {
            if a + l > disp {
                // di dalam atom: sisi terdekat
                return if disp - a > l / 2 { i + 1 } else { i };
            }
            a += l;
        }
        self.lens.len()
    }
    pub fn hit(&self, q: Pos2) -> usize {
        self.idx(self.galley.cursor_from_pos(q - self.pos).index.0)
    }
    pub fn caret(&self, idx: usize) -> Rect {
        self.galley.pos_from_cursor(egui::text::CCursor::new(self.disp(idx))).translate(self.pos.to_vec2())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Virt {
    pub off: usize,
    /// awalan blok: "", "## ", "- ", "> ", ...
    pub pre: String,
}

#[derive(Clone, Debug)]
pub enum Ev {
    Press { start: usize, idx: usize, shift: bool, clicks: u8 },
    Drag { start: usize, idx: usize },
}

#[derive(Default)]
pub struct Rich {
    pub leaf: Option<usize>,
    pub cells: Vec<Cell>,
    pub caret: usize,
    /// ujung lain seleksi: (awal leaf, indeks)
    pub anchor: (usize, usize),
    pub pend: Option<u8>,
    pub virt: Option<Virt>,
    pub object: Option<usize>,
    pub goal: Option<f32>,
    pub reveal: bool,
    pub geoms: Vec<Geom>,
    pub dragging: bool,
    pub blink: f64,
    pub rev: u64,
    pub focus: bool,
}
impl Rich {
    pub fn clear(&mut self) {
        self.leaf = None;
        self.virt = None;
        self.object = None;
        self.pend = None;
    }
    pub fn active(&self) -> bool {
        self.leaf.is_some() || self.virt.is_some() || self.object.is_some()
    }
    pub fn empty_sel(&self) -> bool {
        self.leaf.map(|l| self.anchor == (l, self.caret)).unwrap_or(true)
    }
    /// Rentang terseleksi dalam leaf ini.
    pub fn sel_in(&self, start: usize, n: usize) -> Option<(usize, usize)> {
        let l = self.leaf?;
        let (a, b) = if self.anchor <= (l, self.caret) { (self.anchor, (l, self.caret)) } else { ((l, self.caret), self.anchor) };
        if start < a.0 || start > b.0 {
            return None;
        }
        let x = if start == a.0 { a.1 } else { 0 };
        let y = if start == b.0 { b.1 } else { n };
        (x < y).then_some((x.min(n), y.min(n)))
    }
}

pub fn job(cs: &[Cell], p: &theme::Pal, size: f32, bold: bool, color: Color32) -> (LayoutJob, Vec<usize>) {
    let mut j = LayoutJob::default();
    let mut lens = Vec::with_capacity(cs.len());
    let mut i = 0;
    while i < cs.len() {
        let c = &cs[i];
        let mut s = String::new();
        let mut k = i;
        while k < cs.len() && cs[k].st == c.st && cs[k].link.is_some() == c.link.is_some() && matches!(cs[k].g, G::Img { .. }) == matches!(c.g, G::Img { .. }) && (k == i || !matches!(c.g, G::Atom { .. }) && !matches!(cs[k].g, G::Atom { .. })) {
            s += &cs[k].show();
            lens.push(cs[k].len());
            k += 1;
        }
        i = k;
        let st = c.st | if matches!(&c.g, G::Atom { raw, .. } if raw.starts_with("[^")) { md::SUP } else { 0 };
        let code = st & (md::CODE | md::KBD) != 0;
        let small = st & (md::SUB | md::SUP) != 0;
        let b = bold || st & md::BOLD != 0;
        let sz = size * if code { 0.88 } else if small { 0.75 } else { 1.0 };
        let fam = if code { if b { theme::mono_bold() } else { egui::FontFamily::Monospace } } else { theme::rfam(b, st & md::ITALIC != 0) };
        let col = if c.link.is_some() { p.link } else { color };
        let mut f = TextFormat { font_id: egui::FontId::new(sz, fam), color: col, line_height: Some(size * 1.5), valign: Align::Center, ..Default::default() };
        if st & md::SUP != 0 {
            f.valign = Align::TOP;
        }
        if code || matches!(c.g, G::Img { .. }) {
            f.background = p.code_bg;
            f.expand_bg = 2.0;
            f.line_height = Some(sz * 1.25);
            f.valign = Align::BOTTOM;
        }
        if st & md::STRIKE != 0 {
            f.strikethrough = Stroke::new(1.0, col);
        }
        if st & md::UNDER != 0 {
            f.underline = Stroke::new(1.0, col);
        }
        j.append(&s, 0.0, f);
    }
    if cs.is_empty() || matches!(cs.last().map(|c| &c.g), Some(G::Br)) {
        // baris kosong tetap punya tinggi
        j.append("", 0.0, TextFormat { font_id: egui::FontId::new(size, theme::rfam(bold, false)), color, line_height: Some(size * 1.5), ..Default::default() });
    }
    (j, lens)
}

// ---------------------------------------------------------------- operasi

impl Doc {
    fn src(&self) -> String {
        self.buf.text()
    }
    pub fn rich_leaves(&self) -> Vec<Leaf> {
        leaves(&self.view.tree, &self.src())
    }
    fn leaf_at(&self, start: usize) -> Option<Leaf> {
        self.rich_leaves().into_iter().find(|l| l.inner.start == start)
    }
    /// Ganti rentang sumber (hanya bagian yang berbeda) lalu urai ulang.
    fn put(&mut self, r: Range<usize>, new: &str, typing: bool) {
        let t = self.src();
        let old = &t[r.clone()];
        if old != new {
            let mut pre = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
            while !old.is_char_boundary(pre) || !new.is_char_boundary(pre) {
                pre -= 1;
            }
            let max = old.len().min(new.len()) - pre;
            let mut suf = old.bytes().rev().zip(new.bytes().rev()).take(max).take_while(|(a, b)| a == b).count();
            while !old.is_char_boundary(old.len() - suf) || !new.is_char_boundary(new.len() - suf) {
                suf -= 1;
            }
            let (a, z) = (self.buf.pos_of(r.start + pre), self.buf.pos_of(r.start + old.len() - suf));
            self.buf.sel = Sel::at(z);
            self.buf.begin();
            let e = self.buf.replace(a, z, &new[pre..new.len() - suf]);
            self.buf.sel = Sel::at(e);
            self.buf.commit(typing);
            self.edited = Instant::now();
        }
        self.view.update(&self.buf.text(), self.buf.rev);
        self.rich.rev = self.buf.rev;
    }
    /// Awalan baris lanjutan ("> ", spasi indentasi) untuk posisi sumber.
    fn cont_prefix(&self, off: usize) -> String {
        let t = self.src();
        let ls = t[..off].rfind('\n').map(|i| i + 1).unwrap_or(0);
        t[ls..off].chars().map(|c| if c == '>' { '>' } else { ' ' }).collect()
    }
    fn line_prefix(&self, off: usize) -> String {
        let t = self.src();
        let ls = t[..off].rfind('\n').map(|i| i + 1).unwrap_or(0);
        t[ls..off].to_string()
    }
    fn leaf_md(&self, l: &Leaf, cs: &[Cell]) -> String {
        let br = match l.kind {
            LK::Cell | LK::Head(_) => "<br>".to_string(),
            _ => format!("\\\n{}", self.cont_prefix(l.inner.start)),
        };
        // spasi dan baris keras di ujung tidak punya arti di Markdown
        let mut n = cs.len();
        if l.kind != LK::Code {
            while n > 0 && (cs[n - 1].blank() || cs[n - 1].g == G::Br) {
                n -= 1;
            }
        }
        to_md(&cs[..n], l.kind, &br)
    }
    /// Rentang sumber leaf termasuk spasi sisa di ujung barisnya.
    fn full(&self, l: &Leaf) -> Range<usize> {
        if matches!(l.kind, LK::Code | LK::Cell) {
            return l.inner.clone();
        }
        let t = self.src();
        let e = l.inner.end;
        e.max(l.inner.start)..e + t[e..].len() - t[e..].trim_start_matches([' ', '\t']).len()
    }
    fn span(&self, l: &Leaf) -> Range<usize> {
        l.inner.start..self.full(l).end
    }
    fn focus_leaf(&mut self, l: &Leaf, idx: usize) {
        self.rich.virt = None;
        self.rich.object = None;
        self.rich.cells = l.cells.clone();
        self.rich.leaf = Some(l.inner.start);
        self.rich.caret = idx.min(l.cells.len());
        self.rich.anchor = (l.inner.start, self.rich.caret);
        self.rich.reveal = true;
        self.rich.goal = None;
        self.rich.pend = None;
        self.rich.rev = self.buf.rev;
        self.rich.focus = true;
    }
    pub fn rich_focus(&mut self, start: usize, idx: usize, extend: bool) {
        let a = self.rich.anchor;
        let had = self.rich.leaf.is_some();
        // leaf fokus lama: isi lokal mungkin lebih baru (spasi akhir)
        if self.rich.leaf == Some(start) {
            self.rich.caret = idx.min(self.rich.cells.len());
            if !extend {
                self.rich.anchor = (start, self.rich.caret);
            }
            self.rich.reveal = true;
            self.rich.pend = None;
            self.rich.focus = true;
            self.buf.break_group();
            return;
        }
        if let Some(l) = self.leaf_at(start) {
            self.buf.break_group();
            self.focus_leaf(&l, idx);
            if extend && had {
                self.rich.anchor = a;
            }
        }
    }
    /// Sesuaikan keadaan bila sumber berubah dari luar (undo, toolbar).
    pub fn rich_sync(&mut self) {
        if self.rich.rev == self.buf.rev || !self.rich.active() {
            return;
        }
        self.rich.rev = self.buf.rev;
        self.view.update(&self.buf.text(), self.buf.rev);
        if let Some(s) = self.rich.leaf {
            match self.leaf_at(s) {
                Some(l) => {
                    let c = self.rich.caret;
                    self.focus_leaf(&l, c);
                    self.rich.reveal = false;
                }
                None => self.rich.clear(),
            }
        } else {
            self.rich.clear();
        }
    }
    /// Fokus ke leaf terdekat dari offset sumber.
    pub fn rich_goto(&mut self, off: usize) {
        self.view.update(&self.buf.text(), self.buf.rev);
        let ls = self.rich_leaves();
        let l = ls.iter().find(|l| l.inner.start <= off && off <= l.inner.end).or_else(|| ls.iter().find(|l| l.inner.start >= off)).or(ls.last()).cloned();
        match l {
            Some(l) => {
                // offset sumber -> sel: taksir dari teks sumber sebelum offset
                let t = self.src();
                let idx = if off <= l.inner.start {
                    0
                } else if off >= l.inner.end {
                    l.cells.len()
                } else {
                    let b = md::parse(&t[l.inner.start..off]);
                    b.blocks.first().map(|k| if let Kind::Para(v, _) = &k.kind { cells(&b, v).len() } else { 0 }).unwrap_or(0)
                };
                self.focus_leaf(&l, idx);
            }
            None => self.rich_virt(off, ""),
        }
        self.rich.rev = self.buf.rev;
    }
    pub fn rich_virt(&mut self, off: usize, pre: &str) {
        self.rich.clear();
        self.buf.break_group();
        self.rich.cells.clear();
        self.rich.caret = 0;
        self.rich.virt = Some(Virt { off: off.min(self.buf.len_bytes()), pre: pre.into() });
        self.rich.reveal = true;
        self.rich.focus = true;
        self.rich.rev = self.buf.rev;
    }
    fn block_end(&self, top: usize) -> usize {
        let t = self.src();
        self.view.tree.blocks.get(top).map(|b| b.src.start + t[b.src.clone()].trim_end().len()).unwrap_or(t.len())
    }
    /// Tulis isi leaf fokus ke sumber.
    fn write_leaf(&mut self, typing: bool) {
        let Some(s) = self.rich.leaf else { return };
        let Some(l) = self.leaf_at(s) else { return };
        let mut text = self.leaf_md(&l, &self.rich.cells);
        let t = self.src();
        if l.kind == LK::Empty && !t[..s].ends_with(' ') && !text.is_empty() {
            text.insert(0, ' ');
            self.put(self.span(&l), &text, typing);
            self.refind(s + 1);
            return;
        }
        // paragraf biasa yang dikosongkan: jadi baris kosong sementara
        let plain = l.kind == LK::Para && l.item.is_none() && self.line_prefix(s).trim().is_empty();
        if text.trim().is_empty() && plain {
            let (caret, cells) = (self.rich.caret, self.rich.cells.clone());
            self.put(self.span(&l), "", typing);
            self.rich_virt(s, "");
            self.rich.cells = cells;
            self.rich.caret = caret;
            return;
        }
        // sel atau judul: spasi ujung disimpan lokal saja
        if l.kind != LK::Code {
            let lead = text.len() - text.trim_start().len();
            text = text[lead..].to_string();
            if l.kind == LK::Cell {
                text = text.trim_end().to_string();
            }
        }
        self.put(self.span(&l), &text, typing);
        self.refind(s);
    }
    /// Cari leaf fokus setelah urai ulang; isi lokal dipertahankan.
    fn refind(&mut self, near: usize) {
        let ls = self.rich_leaves();
        let l = ls.iter().find(|l| l.inner.start == near).or_else(|| ls.iter().filter(|l| l.inner.start.abs_diff(near) <= 4).min_by_key(|l| l.inner.start.abs_diff(near)));
        match l {
            Some(l) => {
                let same = self.rich.anchor.0 == self.rich.leaf.unwrap_or(usize::MAX);
                self.rich.leaf = Some(l.inner.start);
                if same {
                    self.rich.anchor.0 = l.inner.start;
                }
            }
            None => self.rich.clear(),
        }
        self.rich.rev = self.buf.rev;
    }
    /// Wujudkan baris kosong sementara menjadi blok sungguhan.
    fn materialize(&mut self, raw: Option<&str>, typing: bool) {
        let Some(v) = self.rich.virt.clone() else { return };
        let t = self.src();
        let off = v.off.min(t.len());
        let kind = if v.pre.starts_with('#') { LK::Head(1) } else { LK::Para };
        let body = match raw {
            Some(r) => r.to_string(),
            None => to_md(&self.rich.cells, kind, "\\\n").trim_start().to_string(),
        };
        let nl = |s: &str, end: bool| {
            let n = if end { s.len() - s.trim_end_matches('\n').len() } else { s.len() - s.trim_start_matches('\n').len() };
            2usize.saturating_sub(n)
        };
        let (a, z) = (&t[..off], &t[off..]);
        let k1 = if a.trim().is_empty() { 0 } else { nl(a, true) };
        let k2 = if z.trim().is_empty() { 0 } else { nl(z, false) };
        let text = format!("{}{}{body}{}", "\n".repeat(k1), v.pre, "\n".repeat(k2));
        let (cells, caret) = (self.rich.cells.clone(), self.rich.caret);
        self.put(off..off, &text, typing);
        let start = off + k1 + v.pre.len();
        self.rich.virt = None;
        if raw.is_some() {
            self.rich_goto(start + body.len());
            return;
        }
        match self.leaf_at(start) {
            Some(l) => {
                self.focus_leaf(&l, caret);
                self.rich.cells = cells;
                self.rich.caret = caret;
                self.rich.anchor = (start, caret);
            }
            None => self.rich_goto(start),
        }
    }

    fn style_at(&self) -> (u8, Option<Rc<Lk>>) {
        let c = self.rich.caret;
        let prev = c.checked_sub(1).and_then(|i| self.rich.cells.get(i));
        let next = self.rich.cells.get(c);
        let st = self.rich.pend.unwrap_or_else(|| prev.map(|p| p.st).unwrap_or(0));
        // atom dan superskrip catatan kaki tidak menular
        let st = if matches!(prev.map(|p| &p.g), Some(G::Atom { .. } | G::Img { .. })) && self.rich.pend.is_none() { 0 } else { st };
        let link = match (prev, next) {
            (Some(a), Some(b)) if a.link == b.link => a.link.clone().filter(|l| !l.auto),
            _ => None,
        };
        (st, link)
    }

    /// Hapus seleksi. true bila ada yang dihapus.
    pub fn rich_delete_sel(&mut self) -> bool {
        let Some(s) = self.rich.leaf else { return false };
        if self.rich.empty_sel() {
            return false;
        }
        if self.rich.anchor.0 == s {
            let (a, b) = (self.rich.anchor.1.min(self.rich.caret), self.rich.anchor.1.max(self.rich.caret).min(self.rich.cells.len()));
            self.rich.cells.drain(a..b);
            self.rich.caret = a;
            self.rich.anchor = (s, a);
            self.write_leaf(false);
            return true;
        }
        let (x, y) = if self.rich.anchor < (s, self.rich.caret) { (self.rich.anchor, (s, self.rich.caret)) } else { ((s, self.rich.caret), self.rich.anchor) };
        let (Some(la), Some(lb)) = (self.leaf_at(x.0), self.leaf_at(y.0)) else { return false };
        let bad = |k: LK| matches!(k, LK::Cell | LK::Code);
        // seleksi menutupi semuanya: boleh walau ujungnya tabel/kode
        if bad(la.kind) || bad(lb.kind) {
            if x.1 == 0 && y.1 >= lb.cells.len() {
                let (a, b) = (self.view.tree.blocks[la.top].src.start, self.block_end(lb.top));
                self.put(a..b, "", false);
                self.rich_virt(a, "");
                return true;
            }
            return false;
        }
        let mut cs = la.cells[..x.1.min(la.cells.len())].to_vec();
        cs.extend_from_slice(&lb.cells[y.1.min(lb.cells.len())..]);
        let text = self.leaf_md(&la, &cs);
        self.put(la.inner.start..lb.inner.end, &text, false);
        match self.leaf_at(la.inner.start) {
            Some(l) => self.focus_leaf(&l, x.1),
            None => self.rich_virt(la.inner.start, ""),
        }
        self.rich.caret = x.1.min(self.rich.cells.len());
        true
    }

    /// Markdown dari seleksi.
    pub fn rich_copy(&self) -> String {
        let Some(s) = self.rich.leaf else { return String::new() };
        if self.rich.empty_sel() {
            return String::new();
        }
        let get = |st: usize| -> Option<Leaf> {
            let mut l = self.leaf_at(st)?;
            if st == s {
                l.cells = self.rich.cells.clone();
            }
            Some(l)
        };
        let (x, y) = if self.rich.anchor < (s, self.rich.caret) { (self.rich.anchor, (s, self.rich.caret)) } else { ((s, self.rich.caret), self.rich.anchor) };
        let (Some(la), Some(lb)) = (get(x.0), get(y.0)) else { return String::new() };
        if x.0 == y.0 {
            let cs = &la.cells[x.1.min(la.cells.len())..y.1.min(la.cells.len())];
            let t = ser(cs, la.kind, "\n", 0);
            return if la.kind == LK::Code { t.trim_end_matches('\n').to_string() } else { t };
        }
        let t = self.src();
        let first = self.leaf_md(&la, &la.cells[x.1.min(la.cells.len())..]);
        let last = self.leaf_md(&lb, &lb.cells[..y.1.min(lb.cells.len())]);
        // blok penuh menyertakan penanda barisnya
        let head = if x.1 == 0 { self.line_prefix(la.inner.start) } else { String::new() };
        format!("{head}{first}{}{last}", &t[la.inner.end..lb.inner.start])
    }

    pub fn rich_insert_cells(&mut self, v: Vec<Cell>, typing: bool) {
        self.rich_delete_sel();
        if self.rich.leaf.is_none() && self.rich.virt.is_none() {
            return;
        }
        let c = self.rich.caret.min(self.rich.cells.len());
        let n = v.len();
        self.rich.cells.splice(c..c, v);
        self.rich.caret = c + n;
        if let Some(s) = self.rich.leaf {
            self.rich.anchor = (s, self.rich.caret);
            self.write_leaf(typing);
        } else if self.rich.cells.iter().any(|c| !c.blank()) {
            self.materialize(None, typing);
        }
        self.rich.reveal = true;
        self.rich.goal = None;
    }

    pub fn rich_text(&mut self, s: &str, typing: bool) {
        // spasi setelah penanda di awal paragraf mengubah jenis blok
        if s == " " && self.auto_block() {
            return;
        }
        let code = self.rich.leaf.and_then(|l| self.leaf_at(l)).map(|l| l.kind == LK::Code).unwrap_or(false);
        let (st, link) = if code { (0, None) } else { self.style_at() };
        let v = s.chars().filter(|c| !c.is_control() || *c == '\t').map(|c| Cell { g: G::C(c), st, link: link.clone() }).collect();
        self.rich_insert_cells(v, typing);
        if !code && matches!(s, "*" | "`" | "~" | "_") {
            self.auto_inline();
        }
    }

    fn auto_block(&mut self) -> bool {
        let plain_before: String = self.rich.cells[..self.rich.caret.min(self.rich.cells.len())].iter().map(|c| c.show()).collect();
        let m = plain_before.as_str();
        let d = m.chars().take_while(|c| c.is_ascii_digit()).count();
        let pre = match m {
            "#" | "##" | "###" | "####" | "#####" | "######" => format!("{m} "),
            "-" | "*" | "+" => "- ".into(),
            ">" => "> ".into(),
            "[]" | "[ ]" | "-[]" | "-[ ]" => "- [ ] ".into(),
            "[x]" | "-[x]" => "- [x] ".into(),
            _ if d > 0 && d < 4 && (&m[d..] == "." || &m[d..] == ")") => format!("{}. ", &m[..d]),
            _ => return false,
        };
        if let Some(v) = self.rich.virt.clone() {
            // "[ ]" di dalam butir kosong
            let pre = if v.pre == "- " && pre.starts_with("- [") { pre } else if v.pre.is_empty() { pre } else { return false };
            self.rich.cells.drain(..self.rich.caret.min(self.rich.cells.len()));
            self.rich.caret = 0;
            self.rich.virt = Some(Virt { off: v.off, pre });
            return true;
        }
        let Some(l) = self.rich.leaf.and_then(|s| self.leaf_at(s)) else { return false };
        let lp = self.line_prefix(l.inner.start);
        if l.kind != LK::Para || !self.rich.empty_sel() {
            return false;
        }
        let rest = self.rich.cells[self.rich.caret..].to_vec();
        let s = l.inner.start;
        if l.item.is_some() && pre.starts_with("- [") && ops::marker(lp.trim_start()) == 2 {
            // butir biasa -> tugas
            let r = self.leaf_md(&l, &rest);
            let box_ = &pre[2..];
            self.put(l.inner.clone(), &format!("{box_}{r}"), false);
            self.rich_goto(s + box_.len());
            self.rich.caret = 0;
            self.rich.anchor.1 = 0;
            return true;
        }
        if l.item.is_some() || !lp.trim().is_empty() {
            return false;
        }
        if norm(&rest).is_empty() {
            self.put(l.inner.clone(), "", false);
            self.rich_virt(s, &pre);
            return true;
        }
        let r = self.leaf_md(&l, &rest);
        self.put(l.inner.clone(), &format!("{pre}{r}"), false);
        if let Some(l) = self.leaf_at(s + pre.len()) {
            self.focus_leaf(&l, 0);
        }
        true
    }

    /// `**x**`, `*x*`, `` `x` ``, `~~x~~` yang baru diketik menjadi gaya.
    fn auto_inline(&mut self) {
        let Some(s) = self.rich.leaf else { return };
        let c = self.rich.caret;
        let text: Vec<char> = self.rich.cells[..c].iter().map(|x| if let G::C(k) = x.g { if x.st & md::CODE != 0 { '\u{1}' } else { k } } else { '\u{1}' }).collect();
        for (mark, bit) in [("**", md::BOLD), ("~~", md::STRIKE), ("`", md::CODE), ("*", md::ITALIC), ("_", md::ITALIC)] {
            let m: Vec<char> = mark.chars().collect();
            let n = m.len();
            if text.len() < 2 * n + 1 || text[text.len() - n..] != m[..] {
                continue;
            }
            let end = text.len() - n;
            // "**" yang belum lengkap bukan miring
            if n == 1 && m[0] != '`' && text[end - 1] == m[0] {
                continue;
            }
            let Some(st) = (0..=end.saturating_sub(n + 1)).rev().find(|i| text[*i..*i + n] == m[..]) else { continue };
            let inner = st + n..end;
            let before_ok = st == 0 || !(text[st - 1].is_alphanumeric() || text[st - 1] == m[0]);
            if text[inner.start].is_whitespace() || text[inner.end - 1].is_whitespace() || text[inner.clone()].contains(&'\u{1}') || text[inner.clone()].contains(&m[0]) || !before_ok {
                continue;
            }
            self.rich.cells.drain(end..end + n);
            for x in &mut self.rich.cells[inner.clone()] {
                x.st |= bit;
            }
            self.rich.cells.drain(st..st + n);
            self.rich.caret = c - 2 * n;
            self.rich.anchor = (s, self.rich.caret);
            self.rich.pend = Some(self.rich.cells.get(self.rich.caret.saturating_sub(1)).map(|x| x.st & !bit).unwrap_or(0));
            let p = self.rich.pend;
            self.buf.break_group();
            self.write_leaf(false);
            self.rich.pend = p;
            return;
        }
    }

    /// Gaya pada seleksi, atau untuk ketikan berikutnya.
    pub fn rich_style(&mut self, bit: u8) {
        let Some(s) = self.rich.leaf else {
            self.rich.pend = Some(self.rich.pend.unwrap_or(0) ^ bit);
            return;
        };
        if self.leaf_at(s).map(|l| l.kind == LK::Code).unwrap_or(true) {
            return;
        }
        let n = self.rich.cells.len();
        if self.rich.empty_sel() {
            let (st, _) = self.style_at();
            self.rich.pend = Some(st ^ bit);
            return;
        }
        let Some((a, b)) = self.rich.sel_in(s, n) else { return };
        if self.rich.anchor.0 != s {
            return;
        }
        let on = self.rich.cells[a..b].iter().filter(|c| !c.blank()).all(|c| c.st & bit != 0);
        for c in &mut self.rich.cells[a..b] {
            if on {
                c.st &= !bit;
            } else {
                c.st |= bit;
            }
        }
        self.write_leaf(false);
    }
    /// Pasang/lepas tautan pada seleksi.
    pub fn rich_link(&mut self, url: &str) {
        let Some(s) = self.rich.leaf else { return };
        let n = self.rich.cells.len();
        let Some((a, b)) = self.rich.sel_in(s, n) else { return };
        let l = (!url.trim().is_empty()).then(|| Rc::new(Lk { url: url.trim().into(), title: String::new(), auto: false }));
        for c in &mut self.rich.cells[a..b] {
            c.link = l.clone();
        }
        self.write_leaf(false);
    }
    pub fn rich_link_at(&self) -> Option<String> {
        let c = self.rich.caret;
        [c.checked_sub(1), Some(c)].into_iter().flatten().find_map(|i| self.rich.cells.get(i)?.link.as_ref().map(|l| l.url.clone()))
    }

    /// Sisipkan potongan Markdown sebaris (gambar, tautan) di kursor.
    pub fn rich_insert_md(&mut self, s: &str) {
        if self.rich.leaf.is_some() {
            let t = md::parse(s);
            if let [Block { kind: Kind::Para(v, _), .. }] = t.blocks.as_slice() {
                let v = cells(&t, v);
                self.rich_insert_cells(v, false);
                return;
            }
        }
        if self.rich.virt.is_none() {
            let end = self.rich.leaf.and_then(|s| self.leaf_at(s)).map(|l| self.block_end(l.top)).unwrap_or(self.buf.len_bytes());
            self.rich_virt(end, "");
        }
        self.materialize(Some(s), false);
    }

    pub fn rich_paste(&mut self, s: &str) {
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        self.rich_delete_sel();
        if let Some(l) = self.rich.leaf.and_then(|x| self.leaf_at(x)) {
            if l.kind == LK::Code {
                let v = s.chars().map(|c| if c == '\n' { Cell { g: G::Br, st: 0, link: None } } else { Cell::ch(c) }).collect();
                return self.rich_insert_cells(v, false);
            }
            if l.kind == LK::Cell {
                let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
                let t = md::parse(&one);
                let v = match t.blocks.as_slice() {
                    [Block { kind: Kind::Para(v, _), .. }] => cells(&t, v),
                    _ => one.chars().map(Cell::ch).collect(),
                };
                return self.rich_insert_cells(v, false);
            }
        }
        let trimmed = s.trim_matches('\n');
        let t = md::parse(trimmed);
        // satu paragraf: sisipkan sebaris
        if !trimmed.contains('\n') {
            if let ([Block { kind: Kind::Para(v, _), .. }], true) = (t.blocks.as_slice(), self.rich.leaf.is_some()) {
                let mut v = cells(&t, v);
                // spasi tepi dibuang parser
                let sp = |n: usize| std::iter::repeat_n(Cell::ch(' '), n);
                let lead = trimmed.len() - trimmed.trim_start().len();
                let tail = trimmed.len() - trimmed.trim_end().len();
                v = sp(lead).chain(v).chain(sp(tail)).collect();
                return self.rich_insert_cells(v, false);
            }
        }
        if trimmed.trim().is_empty() {
            return;
        }
        if self.rich.virt.is_some() {
            return self.materialize(Some(trimmed), false);
        }
        let Some(l) = self.rich.leaf.and_then(|x| self.leaf_at(x)) else { return };
        // blok: belah paragraf di kursor bila di tengah
        let c = self.rich.caret;
        let plain = l.item.is_none() && self.line_prefix(l.inner.start).trim().is_empty() && l.kind == LK::Para;
        if plain && c > 0 && c < self.rich.cells.len() {
            let a = self.leaf_md(&l, &self.rich.cells[..c]);
            let b = self.leaf_md(&l, &self.rich.cells[c..]);
            let s = l.inner.start;
            self.put(l.inner.clone(), &format!("{a}\n\n{trimmed}\n\n{b}"), false);
            self.rich_goto(s + a.len() + 2 + trimmed.len());
        } else {
            let off = if plain && c == 0 { l.inner.start } else { self.block_end(l.top) };
            self.rich_virt(off, "");
            self.materialize(Some(trimmed), false);
        }
    }

    // ---------------- Enter, Backspace, Tab

    pub fn rich_enter(&mut self, soft: bool) {
        self.rich_delete_sel();
        self.buf.break_group();
        if let Some(v) = self.rich.virt.clone() {
            // butir/kutipan kosong: keluar dari blok
            if !v.pre.is_empty() {
                self.rich.virt = Some(Virt { off: v.off, pre: String::new() });
            } else {
                let t: String = self.rich.cells.iter().map(|c| c.show()).collect();
                if t.trim() == "---" || t.trim() == "***" {
                    self.materialize(Some("---"), false);
                }
            }
            return;
        }
        if let Some(i) = self.rich.object {
            let e = self.block_end(i);
            return self.rich_virt(e, "");
        }
        let Some(l) = self.rich.leaf.and_then(|s| self.leaf_at(s)) else { return };
        let c = self.rich.caret.min(self.rich.cells.len());
        let (a, b) = (self.rich.cells[..c].to_vec(), self.rich.cells[c..].to_vec());
        let blank = |v: &[Cell]| norm(v).is_empty();
        let s = l.inner.start;
        let end = self.block_end(l.top);
        let br = Cell { g: G::Br, st: 0, link: None };
        match l.kind {
            LK::Code => return self.rich_insert_cells(vec![br], false),
            LK::Cell if soft => return self.rich_insert_cells(vec![br], false),
            LK::Cell => return self.rich_cell(0, 1),
            _ if soft => {
                // baris keras di akhir paragraf tidak bertahan tanpa isi sesudahnya
                return self.rich_insert_cells(vec![br], false);
            }
            LK::Empty => return self.rich_unlist(&l),
            _ => {}
        }
        let text: String = self.rich.cells.iter().map(|c| c.show()).collect();
        let lp = self.line_prefix(s);
        let plain = l.item.is_none() && lp.trim().is_empty();
        if l.kind == LK::Para && plain && c == self.rich.cells.len() {
            if matches!(text.trim(), "---" | "***" | "___") {
                self.put(l.inner.clone(), "---", false);
                let e = self.block_end(self.view.block_at(s));
                return self.rich_virt(e, "");
            }
            if let Some(lang) = text.strip_prefix("```") {
                if !lang.contains('`') {
                    let code = format!("```{}\n\n```", lang.trim());
                    self.put(l.inner.clone(), &code, false);
                    return self.rich_goto(s + code.find('\n').unwrap() + 1);
                }
            }
        }
        // butir daftar
        let mark = ops::marker(lp.trim_start_matches([' ', '>', '\t']));
        if l.item.is_some() && mark > 0 && l.kind == LK::Para {
            let body = lp.trim_start_matches([' ', '>', '\t']);
            let ind = &lp[..lp.len() - body.len()];
            let mk = &body[..mark.min(body.len())];
            let next = if mk.starts_with("- [") {
                "- [ ] ".to_string()
            } else if let Ok(n) = mk.trim_end().trim_end_matches(['.', ')']).parse::<u64>() {
                format!("{}{} ", n + 1, &mk.trim_end()[mk.trim_end().len() - 1..])
            } else {
                mk.to_string()
            };
            let (x, y) = (self.leaf_md(&l, &a), self.leaf_md(&l, &b));
            let x = x.trim_end();
            self.put(self.span(&l), &format!("{x}\n{ind}{next}{}", y.trim_start()), false);
            let at = s + x.len() + 1 + ind.len() + next.len();
            return match self.leaf_at(at) {
                Some(n) => self.focus_leaf(&n, 0),
                None => self.rich_goto(at),
            };
        }
        if blank(&b) {
            return self.rich_virt(end, "");
        }
        if blank(&a) {
            // sisip baris kosong di atas
            let st = self.view.tree.blocks[l.top].src.start;
            return self.rich_virt(st, "");
        }
        let setext = matches!(l.kind, LK::Head(_)) && !lp.contains('#');
        if setext {
            return self.rich_virt(end, "");
        }
        let cont = self.cont_prefix(s);
        // sisa judul menjadi paragraf biasa
        let cont = if matches!(l.kind, LK::Head(_)) { lp.chars().map(|c| if c == '>' { '>' } else { ' ' }).collect::<String>().trim_end().to_string() } else { cont };
        let cont = if cont.trim().is_empty() && l.item.is_none() { String::new() } else if cont.ends_with('>') { cont + " " } else { cont };
        let para = Leaf { kind: LK::Para, ..l.clone() };
        let (x, y) = (self.leaf_md(&l, &a), self.leaf_md(&para, &b));
        let x = x.trim_end();
        let mid = format!("{x}\n{}\n{cont}", cont.trim_end());
        self.put(self.span(&l), &format!("{mid}{}", y.trim_start()), false);
        let at = s + mid.len();
        match self.leaf_at(at) {
            Some(n) => self.focus_leaf(&n, 0),
            None => self.rich_goto(at),
        }
    }

    /// Butir kosong: naik satu tingkat, atau keluar dari daftar.
    fn rich_unlist(&mut self, l: &Leaf) {
        let t = self.src();
        let s = l.inner.start;
        let ls = t[..s].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let le = t[s..].find('\n').map(|i| s + i).unwrap_or(t.len());
        let lp = &t[ls..s];
        let ind = lp.len() - lp.trim_start_matches(' ').len();
        if ind >= 2 && l.kind == LK::Empty {
            let cut = ind.min(4);
            self.put(ls..ls + cut, "", false);
            return match self.leaf_at(s - cut) {
                Some(n) => self.focus_leaf(&n, 0),
                None => self.rich_goto(s - cut),
            };
        }
        if l.kind == LK::Empty {
            // hapus barisnya; bila di tengah daftar, daftar terbelah
            let rest = t[le..].trim_start_matches('\n');
            let more = ops::marker(rest) > 0;
            let a = ls.saturating_sub((ls > 0) as usize);
            self.put(a..le, if more { "\n" } else { "" }, false);
            return self.rich_virt(a, "");
        }
        // butir berisi: jadikan paragraf
        let body = lp.trim_start();
        let m = ops::marker(body);
        if m == 0 {
            return;
        }
        let before = t[..ls].trim_end_matches('\n').len();
        let gap = if ls == 0 { 0 } else { ls - before };
        let nl = "\n".repeat(2usize.saturating_sub(gap).min(if ls == 0 { 0 } else { 2 }));
        let end = l.inner.end;
        let after = &t[end..];
        let tail = if after.trim().is_empty() || after.starts_with("\n\n") { "" } else { "\n" };
        let md = self.leaf_md(l, &self.rich.cells);
        self.put(ls..end, &format!("{nl}{md}{tail}"), false);
        let at = ls + nl.len();
        match self.leaf_at(at) {
            Some(n) => self.focus_leaf(&n, 0),
            None => self.rich_goto(at),
        }
    }

    pub fn rich_backspace(&mut self, word: bool) {
        if self.rich_delete_sel() {
            return;
        }
        if let Some(v) = self.rich.virt.clone() {
            if self.rich.caret > 0 {
                self.rich.caret -= 1;
                self.rich.cells.remove(self.rich.caret);
            } else if !v.pre.is_empty() {
                self.rich.virt = Some(Virt { off: v.off, pre: String::new() });
            } else {
                // kembali ke akhir teks sebelumnya
                let p = self.rich_leaves().into_iter().filter(|l| l.inner.start < v.off.max(1)).next_back();
                if let Some(l) = p {
                    let n = l.cells.len();
                    self.focus_leaf(&l, n);
                }
            }
            return;
        }
        if let Some(i) = self.rich.object {
            return self.rich_delete_block(i);
        }
        let Some(s) = self.rich.leaf else { return };
        let c = self.rich.caret.min(self.rich.cells.len());
        if c > 0 {
            let mut a = c - 1;
            if word {
                while a > 0 && self.rich.cells[a].blank() {
                    a -= 1;
                }
                let w = self.rich.cells[a].word();
                while a > 0 && self.rich.cells[a - 1].word() == w && !self.rich.cells[a - 1].blank() {
                    a -= 1;
                }
            }
            self.rich.cells.drain(a..c);
            self.rich.caret = a;
            self.rich.anchor = (s, a);
            self.write_leaf(true);
            self.rich.reveal = true;
            return;
        }
        self.buf.break_group();
        let Some(l) = self.leaf_at(s) else { return };
        let t = self.src();
        match l.kind {
            LK::Cell => {}
            LK::Code => {
                if l.cells.is_empty() {
                    self.rich_delete_block(l.top);
                }
            }
            LK::Empty => self.rich_unlist(&l),
            LK::Head(_) => {
                // judul -> paragraf
                let lp = self.line_prefix(s);
                let h = lp.trim_end().len() - lp.trim_end().trim_end_matches('#').len();
                if h == 0 {
                    return;
                }
                let from = s - (lp.len() - (lp.trim_end().len() - h));
                if l.cells.is_empty() {
                    self.put(from..s, "", false);
                    return self.rich_virt(from, "");
                }
                let para = Leaf { kind: LK::Para, ..l.clone() };
                let m = self.leaf_md(&para, &self.rich.cells);
                self.put(from..l.inner.end, &m, false);
                self.rich_goto(from);
            }
            LK::Para => {
                let lp = self.line_prefix(s);
                let body = lp.trim_start_matches([' ', '>', '\t']);
                if l.item.is_some() && ops::marker(body) > 0 {
                    let ind = lp.len() - lp.trim_start_matches(' ').len();
                    if ind >= 2 {
                        self.rich_indent(false);
                    } else if !lp.contains('>') {
                        self.rich_unlist(&l);
                    }
                    return;
                }
                // gabung dengan teks sebelumnya
                let ls = self.rich_leaves();
                let Some(k) = ls.iter().position(|x| x.inner.start == s) else { return };
                let prev_top = l.top.checked_sub(1).and_then(|i| self.view.tree.blocks.get(i));
                let obj = prev_top.map(|b| matches!(b.kind, Kind::Rule) || (!matches!(b.kind, Kind::List { .. } | Kind::Quote(..)) && !ls.iter().any(|x| x.top == l.top - 1))).unwrap_or(false);
                if obj && (k == 0 || ls[k - 1].top < l.top - 1) {
                    self.rich.clear();
                    self.rich.object = Some(l.top - 1);
                    self.rich.focus = true;
                    return;
                }
                let Some(p) = k.checked_sub(1).map(|i| ls[i].clone()) else { return };
                if matches!(p.kind, LK::Cell | LK::Code) {
                    let n = p.cells.len();
                    return self.focus_leaf(&p, n);
                }
                let mut cs = p.cells.clone();
                let n = cs.len();
                cs.extend(self.rich.cells.clone());
                let m = self.leaf_md(&p, &cs);
                let sp = if p.kind == LK::Empty && !t[..p.inner.start].ends_with(' ') { " " } else { "" };
                self.put(p.inner.start..l.inner.end, &format!("{sp}{m}"), false);
                match self.leaf_at(p.inner.start + sp.len()) {
                    Some(x) => self.focus_leaf(&x, n),
                    None => self.rich_goto(p.inner.start),
                }
            }
        }
    }

    pub fn rich_delete(&mut self, word: bool) {
        if self.rich_delete_sel() {
            return;
        }
        if let Some(i) = self.rich.object {
            return self.rich_delete_block(i);
        }
        let Some(s) = self.rich.leaf else { return };
        let c = self.rich.caret;
        if c < self.rich.cells.len() {
            let mut e = c + 1;
            if word {
                let w = self.rich.cells[c].word();
                while e < self.rich.cells.len() && self.rich.cells[e].word() == w {
                    e += 1;
                }
            }
            self.rich.cells.drain(c..e);
            return self.write_leaf(true);
        }
        // di akhir: tarik teks berikutnya
        let ls = self.rich_leaves();
        let Some(k) = ls.iter().position(|x| x.inner.start == s) else { return };
        let Some(n) = ls.get(k + 1) else { return };
        if matches!(n.kind, LK::Cell | LK::Code) || matches!(ls[k].kind, LK::Cell | LK::Code) {
            return;
        }
        let m = {
            let mut cs = self.rich.cells.clone();
            cs.extend(n.cells.clone());
            self.leaf_md(&ls[k], &cs)
        };
        self.put(s..n.inner.end, &m, false);
        if let Some(x) = self.leaf_at(s) {
            self.focus_leaf(&x, c);
        }
    }

    pub fn rich_delete_block(&mut self, i: usize) {
        let Some(b) = self.view.tree.blocks.get(i) else { return };
        let st = b.src.start;
        let t = self.src();
        let mut e = self.block_end(i);
        // sisakan satu baris kosong antarblok
        e += t[e..].len() - t[e..].trim_start_matches('\n').len();
        let tail = t[e..].trim().is_empty();
        self.put(st..e, "", false);
        if tail {
            let t = self.src();
            let z = t.trim_end().len();
            self.put(z..t.len(), if z > 0 { "\n" } else { "" }, false);
        }
        self.rich_virt(st.min(self.buf.len_bytes()), "");
    }

    /// Indentasi butir daftar.
    pub fn rich_indent(&mut self, more: bool) {
        let Some(s) = self.rich.leaf else { return };
        let Some(l) = self.leaf_at(s) else { return };
        let Some(it) = l.item.clone() else { return };
        let (a, z) = (self.buf.pos_of(it.start).line, self.buf.pos_of(it.start + self.src()[it.clone()].trim_end().len()).line);
        if more {
            // butir pertama tidak bisa menjorok
            let prev = a.checked_sub(1).map(|i| self.buf.lines[i].clone()).unwrap_or_default();
            if prev.trim().is_empty() || ops::marker(prev.trim_start()) == 0 && !prev.starts_with(' ') {
                return;
            }
        }
        let caret = self.rich.caret;
        let mut d = 0isize;
        let new: Vec<String> = (a..=z)
            .map(|i| {
                let x = &self.buf.lines[i];
                if x.trim().is_empty() {
                    return x.clone();
                }
                if more {
                    d = if i == a { 4 } else { d };
                    format!("    {x}")
                } else {
                    let k = x.chars().take(4).take_while(|c| *c == ' ').count();
                    d = if i == a { -(k as isize) } else { d };
                    x[k..].to_string()
                }
            })
            .collect();
        let (pa, pz) = (self.buf.byte_offset(Pos::new(a, 0)), self.buf.byte_offset(Pos::new(z, self.buf.lines[z].len())));
        self.buf.break_group();
        self.put(pa..pz, &new.join("\n"), false);
        let at = (s as isize + d) as usize;
        match self.leaf_at(at) {
            Some(n) => self.focus_leaf(&n, caret),
            None => self.rich_goto(at),
        }
    }

    /// Pindah sel tabel; di luar baris terakhir menambah baris.
    pub fn rich_cell(&mut self, dx: isize, dy: isize) {
        let Some(s) = self.rich.leaf else { return };
        let Some(l) = self.leaf_at(s) else { return };
        let Kind::Table { at, .. } = &self.view.tree.blocks[l.top].kind else {
            // tabel bersarang: cukup ke leaf tetangga
            return;
        };
        let at = at.clone();
        let Some((r, c)) = at.iter().enumerate().find_map(|(r, row)| row.iter().position(|x| x.start == s).map(|c| (r, c))) else { return };
        let cols = at[0].len().max(1);
        let (mut r, mut c) = (r as isize, c as isize);
        if dx != 0 {
            c += dx;
            if c < 0 {
                r -= 1;
                c = cols as isize - 1;
            } else if c >= cols as isize {
                r += 1;
                c = 0;
            }
        }
        r += dy;
        if r < 0 {
            return;
        }
        if r as usize >= at.len() {
            if dy != 0 {
                let e = self.block_end(l.top);
                return self.rich_virt(e, "");
            }
            let e = self.block_end(l.top);
            self.put(e..e, &format!("\n|{}", "  |".repeat(cols)), false);
        }
        let Kind::Table { at, .. } = &self.view.tree.blocks[l.top].kind else { return };
        let Some(x) = at.get(r as usize).and_then(|w| w.get(c as usize)).map(|x| x.start) else { return };
        if let Some(n) = self.leaf_at(x) {
            let k = n.cells.len();
            self.focus_leaf(&n, k);
            self.rich.anchor = (x, 0);
        }
    }

    /// Baris/kolom tabel: 0 baris bawah, 1 hapus baris, 2 kolom kanan, 3 hapus kolom.
    pub fn rich_table(&mut self, act: u8) -> bool {
        let Some(s) = self.rich.leaf else { return false };
        let Some(l) = self.leaf_at(s) else { return false };
        let Kind::Table { at, .. } = &self.view.tree.blocks[l.top].kind else { return false };
        let Some((r, c)) = at.iter().enumerate().find_map(|(r, row)| row.iter().position(|x| x.start == s).map(|c| (r, c))) else { return false };
        let cols = at[0].len();
        let t = self.src();
        let b = self.view.tree.blocks[l.top].src.clone();
        let body = t[b.clone()].trim_end();
        let mut lines: Vec<String> = body.lines().map(String::from).collect();
        // baris sumber: kepala 0, pemisah 1, data mulai 2
        let li = if r == 0 { 0 } else { r + 1 };
        match act {
            0 => lines.insert(if r == 0 { 2 } else { li + 1 }.min(lines.len()), format!("|{}", "  |".repeat(cols))),
            1 if r > 0 => {
                lines.remove(li);
            }
            2 => {
                for (k, x) in lines.iter_mut().enumerate() {
                    let mut v = ops::split_row(x);
                    v.resize(cols, String::new());
                    v.insert(c + 1, if k == 1 { "---".into() } else { String::new() });
                    *x = format!("| {} |", v.join(" | "));
                }
            }
            3 if cols > 1 => {
                for x in lines.iter_mut() {
                    let mut v = ops::split_row(x);
                    v.resize(cols, String::new());
                    v.remove(c);
                    *x = format!("| {} |", v.join(" | "));
                }
            }
            _ => return false,
        }
        self.buf.break_group();
        let a = b.start;
        self.put(a..a + body.len(), &lines.join("\n"), false);
        let Kind::Table { at, .. } = &self.view.tree.blocks[l.top].kind else {
            self.rich_goto(a);
            return true;
        };
        let (rr, cc) = match act {
            0 => (r + 1, c),
            1 => (r.min(at.len() - 1), c),
            2 => (r, c + 1),
            _ => (r, c.min(at[0].len() - 1)),
        };
        if let Some(x) = at.get(rr).and_then(|w| w.get(cc)).map(|x| x.start) {
            if let Some(n) = self.leaf_at(x) {
                let k = n.cells.len();
                self.focus_leaf(&n, k);
            }
        }
        true
    }

    /// Operasi blok toolbar (judul, daftar, kutipan) memakai ops pada baris sumber.
    pub fn rich_block(&mut self, f: &mut dyn FnMut(&mut Doc)) {
        self.buf.break_group();
        if let Some(v) = self.rich.virt.clone() {
            // baris kosong: pakai penyangga mini untuk menentukan awalannya
            let mut m = Doc::new(0, "", &v.pre, crate::store::Mode::Source);
            m.buf.sel = Sel::at(m.buf.end());
            f(&mut m);
            let t = m.buf.text();
            if t.contains('\n') || ops::marker(&t) != t.len() && !t.is_empty() {
                self.rich.virt = Some(Virt { off: v.off, pre: String::new() });
                self.materialize(Some(t.trim_matches('\n')), false);
            } else {
                self.rich.virt = Some(Virt { off: v.off, pre: t });
            }
            return;
        }
        let Some(s) = self.rich.leaf else { return };
        let Some(l) = self.leaf_at(s) else { return };
        if matches!(l.kind, LK::Code | LK::Cell) {
            // sisipan blok diletakkan setelah blok ini
            let e = self.block_end(l.top);
            self.buf.sel = Sel::at(self.buf.pos_of(e));
        } else {
            self.buf.sel = Sel::at(self.buf.pos_of(l.inner.end));
        }
        let (line, caret) = (self.buf.pos_of(s).line, self.rich.caret);
        let n = self.buf.lines.len();
        f(self);
        self.edited = Instant::now();
        self.view.update(&self.buf.text(), self.buf.rev);
        if self.buf.lines.len() == n {
            let x = self.rich_leaves().into_iter().find(|x| self.buf.pos_of(x.inner.start).line == line);
            if let Some(x) = x {
                self.focus_leaf(&x, caret);
                self.rich.rev = self.buf.rev;
                return;
            }
        }
        let off = self.buf.byte_offset(self.buf.sel.cur);
        self.rich_goto(off);
    }

    pub fn rich_undo(&mut self, undo: bool) {
        let ok = if undo { self.buf.undo() } else { self.buf.redo() };
        if ok {
            self.edited = Instant::now();
            let off = self.buf.byte_offset(self.buf.clamp(self.buf.sel.cur));
            self.rich_goto(off);
        }
    }

    // ---------------- gerak

    fn step(&self, dir: isize, word: bool) -> Option<(usize, usize)> {
        let s = self.rich.leaf?;
        let n = self.rich.cells.len();
        let c = self.rich.caret;
        if dir < 0 && c > 0 || dir > 0 && c < n {
            let mut k = (c as isize + dir) as usize;
            if word {
                let cs = &self.rich.cells;
                if dir > 0 {
                    let w = cs[c].word();
                    while k < n && cs[k].word() == w && !cs[k].blank() {
                        k += 1;
                    }
                    while k < n && cs[k].blank() {
                        k += 1;
                    }
                } else {
                    while k > 0 && cs[k].blank() {
                        k -= 1;
                    }
                    let w = cs[k].word();
                    while k > 0 && cs[k - 1].word() == w && !cs[k - 1].blank() {
                        k -= 1;
                    }
                }
            }
            return Some((s, k));
        }
        let ls = self.rich_leaves();
        let i = ls.iter().position(|l| l.inner.start == s)?;
        if dir < 0 {
            i.checked_sub(1).map(|j| (ls[j].inner.start, ls[j].cells.len()))
        } else {
            ls.get(i + 1).map(|l| (l.inner.start, 0))
        }
    }
    fn vertical(&mut self, down: bool) -> Option<(usize, usize)> {
        let s = self.rich.leaf?;
        let g = self.rich.geoms.iter().find(|g| g.start == s)?.clone();
        let c = g.caret(self.rich.caret);
        let x = *self.rich.goal.get_or_insert(c.center().x);
        let y = if down { c.bottom() + c.height() * 0.5 } else { c.top() - c.height() * 0.5 };
        if y > g.pos.y && y < g.pos.y + g.galley.size().y {
            return Some((s, g.hit(Pos2::new(x, y))));
        }
        let n = self
            .rich
            .geoms
            .iter()
            .filter(|k| if down { k.rect.top() >= g.rect.bottom() - 2.0 } else { k.rect.bottom() <= g.rect.top() + 2.0 })
            .min_by(|a, b| {
                let d = |k: &Geom| if down { k.rect.top() - g.rect.bottom() } else { g.rect.top() - k.rect.bottom() };
                let h = |k: &Geom| (k.rect.left() - x).max(x - k.rect.right()).max(0.0);
                (d(a), h(a)).partial_cmp(&(d(b), h(b))).unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned();
        if let Some(k) = n {
            let yy = if down { k.pos.y + 2.0 } else { k.pos.y + k.galley.size().y - 2.0 };
            return Some((k.start, k.hit(Pos2::new(x, yy))));
        }
        let ls = self.rich_leaves();
        let i = ls.iter().position(|l| l.inner.start == s)?;
        let l = if down { ls.get(i + 1)? } else { &ls[i.checked_sub(1)?] };
        Some((l.inner.start, if down { 0 } else { l.cells.len() }))
    }

    /// Hapus teks "/..." sebelum perintah dijalankan.
    pub fn rich_clear_slash(&mut self) {
        self.rich.cells.clear();
        self.rich.caret = 0;
        if let Some(s) = self.rich.leaf {
            self.rich.anchor = (s, 0);
            self.write_leaf(false);
        }
        self.rich.focus = true;
    }

    /// Proses papan ketik. Mengembalikan gambar yang ditempel, bila ada.
    pub fn rich_input(&mut self, ui: &egui::Ui) -> Option<Arc<egui::ColorImage>> {
        let mut img = None;
        for ev in ui.input(|i| i.events.clone()) {
            match ev {
                Event::Text(t) => {
                    if let Some(i) = self.rich.object.take() {
                        let e = self.block_end(i);
                        self.rich_virt(e, "");
                    }
                    self.rich_text(&t, true);
                }
                Event::Ime(egui::ImeEvent::Commit(t)) => self.rich_text(&t, true),
                Event::Copy => {
                    let t = self.rich_copy();
                    if !t.is_empty() {
                        ui.ctx().copy_text(t);
                    }
                }
                Event::Cut => {
                    let t = self.rich_copy();
                    if !t.is_empty() {
                        ui.ctx().copy_text(t);
                        self.buf.break_group();
                        self.rich_delete_sel();
                    }
                }
                Event::Paste(t) => {
                    self.buf.break_group();
                    self.rich_paste(&t);
                }
                Event::PasteImage(i) => img = Some(i),
                Event::Key { key, pressed: true, modifiers: m, .. } => self.rich_key(key, m),
                _ => continue,
            }
            self.rich.blink = ui.input(|i| i.time);
        }
        img
    }

    fn go(&mut self, to: Option<(usize, usize)>, extend: bool) {
        if let Some((s, i)) = to {
            let goal = self.rich.goal;
            self.rich_focus(s, i, extend);
            self.rich.goal = goal;
        }
    }

    fn rich_key(&mut self, key: Key, m: egui::Modifiers) {
        let ctrl = m.command;
        if !matches!(key, Key::ArrowUp | Key::ArrowDown) {
            self.rich.goal = None;
        }
        // dari objek atau baris sementara, panah pindah ke teks terdekat
        if self.rich.leaf.is_none() && matches!(key, Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight) {
            let off = match (&self.rich.virt, self.rich.object) {
                (Some(v), _) => v.off,
                (_, Some(i)) => self.view.tree.blocks.get(i).map(|b| b.src.start).unwrap_or(0),
                _ => return,
            };
            let ls = self.rich_leaves();
            let l = if matches!(key, Key::ArrowUp | Key::ArrowLeft) { ls.iter().rev().find(|l| l.inner.start < off).or(ls.first()) } else { ls.iter().find(|l| l.inner.start >= off) };
            if let Some(l) = l.cloned() {
                let i = if matches!(key, Key::ArrowUp | Key::ArrowLeft) { l.cells.len() } else { 0 };
                self.focus_leaf(&l, i);
            }
            return;
        }
        match key {
            Key::ArrowLeft | Key::ArrowRight => {
                let dir = if key == Key::ArrowLeft { -1 } else { 1 };
                if !m.shift && !self.rich.empty_sel() && !ctrl {
                    let s = self.rich.leaf.unwrap_or(0);
                    let (x, y) = if self.rich.anchor < (s, self.rich.caret) { (self.rich.anchor, (s, self.rich.caret)) } else { ((s, self.rich.caret), self.rich.anchor) };
                    self.go(Some(if dir < 0 { x } else { y }), false);
                    return;
                }
                let t = self.step(dir, ctrl);
                self.go(t, m.shift);
            }
            Key::ArrowUp | Key::ArrowDown => {
                let t = self.vertical(key == Key::ArrowDown);
                // di bawah teks terakhir: baris baru
                if t.is_none() && key == Key::ArrowDown && !m.shift {
                    let e = self.buf.len_bytes();
                    if let Some(l) = self.rich.leaf.and_then(|s| self.leaf_at(s)) {
                        if matches!(l.kind, LK::Code | LK::Cell) {
                            self.rich_virt(e, "");
                        }
                    }
                    return;
                }
                self.go(t, m.shift);
            }
            Key::Home | Key::End => {
                let ls = self.rich_leaves();
                if ctrl {
                    let l = if key == Key::Home { ls.first() } else { ls.last() };
                    let t = l.map(|l| (l.inner.start, if key == Key::Home { 0 } else { l.cells.len() }));
                    return self.go(t, m.shift);
                }
                let Some(s) = self.rich.leaf else { return };
                let i = match self.rich.geoms.iter().find(|g| g.start == s) {
                    Some(g) => {
                        let c = g.caret(self.rich.caret);
                        g.hit(Pos2::new(if key == Key::Home { g.pos.x - 5000.0 } else { g.pos.x + 50_000.0 }, c.center().y))
                    }
                    None if key == Key::Home => 0,
                    None => self.rich.cells.len(),
                };
                self.go(Some((s, i)), m.shift);
            }
            Key::A if ctrl => {
                let ls = self.rich_leaves();
                if let (Some(a), Some(b)) = (ls.first().cloned(), ls.last().cloned()) {
                    let n = b.cells.len();
                    self.focus_leaf(&b, n);
                    self.rich.anchor = (a.inner.start, 0);
                    self.rich.reveal = false;
                }
            }
            Key::Enter if ctrl => {
                // keluar dari blok keras
                let off = self.rich.leaf.and_then(|s| self.leaf_at(s)).map(|l| if m.shift { self.view.tree.blocks[l.top].src.start } else { self.block_end(l.top) });
                if let Some(o) = off {
                    self.rich_virt(o, "");
                }
            }
            Key::Enter => self.rich_enter(m.shift),
            Key::Backspace => self.rich_backspace(ctrl),
            Key::Delete => self.rich_delete(ctrl),
            Key::Tab => {
                let k = self.rich.leaf.and_then(|s| self.leaf_at(s)).map(|l| (l.kind, l.item.is_some()));
                match k {
                    Some((LK::Cell, _)) => self.rich_cell(if m.shift { -1 } else { 1 }, 0),
                    Some((LK::Code, _)) if !m.shift => self.rich_insert_cells(vec![Cell::ch(' '); 4], false),
                    Some((_, true)) => self.rich_indent(!m.shift),
                    _ => {}
                }
            }
            Key::Space if ctrl => self.rich.pend = Some(0),
            Key::Z if ctrl => self.rich_undo(!m.shift),
            Key::Y if ctrl => self.rich_undo(false),
            Key::Escape => {
                if let Some(s) = self.rich.leaf {
                    self.rich.anchor = (s, self.rich.caret);
                }
            }
            _ => {}
        }
    }

    pub fn rich_event(&mut self, e: Ev) {
        match e {
            Ev::Press { start, idx, shift, clicks } => {
                self.live = None;
                self.rich_focus(start, idx, shift);
                self.rich.goal = None;
                let n = self.rich.cells.len();
                if clicks == 2 {
                    let c = self.rich.caret.min(n.saturating_sub(1));
                    let cs = &self.rich.cells;
                    if c < n {
                        let w = cs[c].word();
                        let (mut a, mut b) = (c, c + 1);
                        while a > 0 && cs[a - 1].word() == w && cs[a - 1].blank() == cs[c].blank() {
                            a -= 1;
                        }
                        while b < n && cs[b].word() == w && cs[b].blank() == cs[c].blank() {
                            b += 1;
                        }
                        self.rich.anchor = (start, a);
                        self.rich.caret = b;
                    }
                } else if clicks >= 3 {
                    self.rich.anchor = (start, 0);
                    self.rich.caret = n;
                }
                self.rich.dragging = clicks == 1;
                self.rich.reveal = false;
            }
            Ev::Drag { start, idx } => {
                let a = self.rich.anchor;
                self.rich_focus(start, idx, true);
                self.rich.anchor = a;
                self.rich.reveal = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Mode;

    fn doc(t: &str) -> Doc {
        let mut d = Doc::new(1, "t", t, Mode::Editor);
        d.refresh_view();
        d
    }
    /// Fokus ke leaf ke-n, posisi i (usize::MAX = akhir).
    fn at(d: &mut Doc, n: usize, i: usize) {
        let l = d.rich_leaves()[n].clone();
        d.rich_focus(l.inner.start, i.min(l.cells.len()), false);
    }
    fn ty(d: &mut Doc, s: &str) {
        for c in s.chars() {
            d.rich_text(&c.to_string(), true);
        }
    }

    #[test]
    fn roundtrip() {
        for s in [
            "Halo **tebal** *miring* ~~coret~~ `kode` [a](http://x.y \"j\") akhir",
            "***dua*** dan **a*b*c** x",
            "5 \\* 3 a_b \\_c\\_ \\[x\\] 1 < 2 & 3",
            "x<br>y <kbd>Ctrl</kbd> <u>u</u> H<sub>2</sub>O",
            ":rocket: $x^2$ kaki[^1] ![g](a.png)",
            "https://a.b/c_d teks",
            "a **b c** d",
            "`` a`b `` x",
        ] {
            let t = md::parse(s);
            let Kind::Para(v, _) = &t.blocks[0].kind else { panic!("{s}") };
            let c = cells(&t, v);
            let out = to_md(&c, LK::Para, "<br>");
            let t2 = md::parse(&out);
            let Kind::Para(v2, _) = &t2.blocks[0].kind else { panic!("{s} -> {out}") };
            assert_eq!(norm(&cells(&t2, v2)), norm(&c), "{s} -> {out}");
        }
        // gaya tumpang tindih tetap terbaca benar
        let mk = |s: &str, st: &[u8]| s.chars().zip(st).map(|(c, s)| Cell { g: G::C(c), st: *s, link: None }).collect::<Vec<_>>();
        for v in [mk("abc", &[1, 3, 2]), mk("a\"b", &[0, 1, 0]), mk("x y", &[1, 1, 1]), mk("(a)b", &[1, 1, 1, 0])] {
            let s = to_md(&v, LK::Para, "<br>");
            let t = md::parse(&s);
            let Kind::Para(w, _) = &t.blocks[0].kind else { panic!() };
            assert_eq!(norm(&cells(&t, w)), norm(&v), "{s}");
        }
        for s in ["# x", "- x", "1. x", "> x", "---", "+ a", "```", "| a", "= ="] {
            let c: Vec<Cell> = s.chars().map(Cell::ch).collect();
            let m = to_md(&c, LK::Para, "\\\n");
            let t = md::parse(&m);
            let Some(Kind::Para(v, _)) = t.blocks.first().map(|b| &b.kind) else { panic!("{s} -> {m}") };
            assert_eq!(md::plain_text(v), s, "{m}");
        }
    }

    #[test]
    fn typing_keeps_rest() {
        let src = "# Judul\n\nSatu **dua** tiga.\n\n- a\n- b\n\n<!-- tetap -->\n\n| x | y |\n|---|---|\n| 1 |  |\n";
        let mut d = doc(src);
        at(&mut d, 1, 8);
        ty(&mut d, "X ");
        assert_eq!(d.buf.text(), src.replace("**dua**", "**duaX** ").replace("**duaX**  tiga", "**duaX** tiga").replace("**duaX** tiga", "**duaX**  tiga"));
        at(&mut d, 0, usize::MAX);
        ty(&mut d, "!");
        assert!(d.buf.text().starts_with("# Judul!\n\n"));
        // sel kosong
        let n = d.rich_leaves().len() - 1;
        at(&mut d, n, 0);
        ty(&mut d, "isi");
        assert!(d.buf.text().contains("| 1 | isi"), "{}", d.buf.text());
        assert!(d.buf.text().contains("<!-- tetap -->"));
        d.rich_cell(1, 0);
        ty(&mut d, "n");
        assert!(d.buf.text().trim_end().ends_with("| n |  |") || d.buf.text().contains("| n"), "{}", d.buf.text());
    }

    #[test]
    fn enter_and_backspace() {
        let mut d = doc("satu dua\n\ntiga\n");
        at(&mut d, 0, 4);
        d.rich_enter(false);
        assert_eq!(d.buf.text(), "satu\n\ndua\n\ntiga\n");
        assert_eq!(d.rich.caret, 0);
        d.rich_backspace(false);
        assert_eq!(d.buf.text(), "satudua\n\ntiga\n");
        assert_eq!(d.rich.caret, 4);
        // paragraf baru di antara
        at(&mut d, 0, usize::MAX);
        d.rich_enter(false);
        assert!(d.rich.virt.is_some());
        assert_eq!(d.buf.text(), "satudua\n\ntiga\n", "baris kosong belum mengubah sumber");
        ty(&mut d, "baru");
        assert_eq!(d.buf.text(), "satudua\n\nbaru\n\ntiga\n");
        for _ in 0..4 {
            d.rich_backspace(false);
        }
        assert!(d.rich.virt.is_some());
        // judul
        let mut d = doc("## Judul\n\nx\n");
        at(&mut d, 0, 2);
        d.rich_enter(false);
        assert_eq!(d.buf.text(), "## Ju\n\ndul\n\nx\n");
        at(&mut d, 0, 0);
        d.rich_backspace(false);
        assert_eq!(d.buf.text(), "Ju\n\ndul\n\nx\n");
    }

    #[test]
    fn lists() {
        let mut d = doc("- satu\n- dua\n\nakhir\n");
        at(&mut d, 0, usize::MAX);
        d.rich_enter(false);
        assert_eq!(d.buf.text(), "- satu\n- \n- dua\n\nakhir\n");
        ty(&mut d, "baru");
        assert_eq!(d.buf.text(), "- satu\n- baru\n- dua\n\nakhir\n");
        d.rich_indent(true);
        assert_eq!(d.buf.text(), "- satu\n    - baru\n- dua\n\nakhir\n");
        ty(&mut d, "!");
        assert!(d.buf.text().contains("    - baru!"));
        d.rich_indent(false);
        assert_eq!(d.buf.text(), "- satu\n- baru!\n- dua\n\nakhir\n");
        // Enter dua kali di akhir keluar dari daftar
        at(&mut d, 2, usize::MAX);
        d.rich_enter(false);
        d.rich_enter(false);
        assert!(d.rich.virt.is_some(), "{:?}", d.buf.text());
        ty(&mut d, "keluar");
        assert_eq!(d.buf.text(), "- satu\n- baru!\n- dua\n\nkeluar\n\nakhir\n");
        // butir dengan sub-butir
        let mut d = doc("- satu\n  - sub\n- dua\n");
        at(&mut d, 0, usize::MAX);
        d.rich_enter(false);
        ty(&mut d, "baru");
        assert_eq!(d.buf.text(), "- satu\n- baru\n  - sub\n- dua\n");
        // nomor dan tugas
        let mut d = doc("1. a\n2. b\n");
        at(&mut d, 1, usize::MAX);
        d.rich_enter(false);
        ty(&mut d, "c");
        assert_eq!(d.buf.text(), "1. a\n2. b\n3. c\n");
        let mut d = doc("- [x] a\n");
        at(&mut d, 0, usize::MAX);
        d.rich_enter(false);
        ty(&mut d, "b");
        assert_eq!(d.buf.text(), "- [x] a\n- [ ] b\n");
        // backspace di awal butir
        let mut d = doc("- a\n- b\n");
        at(&mut d, 1, 0);
        d.rich_backspace(false);
        assert_eq!(d.buf.text(), "- a\n\nb\n");
    }

    #[test]
    fn auto_format() {
        let mut d = doc("");
        d.rich_virt(0, "");
        ty(&mut d, "## Hai");
        assert_eq!(d.buf.text(), "## Hai");
        d.rich_enter(false);
        ty(&mut d, "- satu");
        d.rich_enter(false);
        ty(&mut d, "dua **tebal** x `k` y");
        assert_eq!(d.buf.text(), "## Hai\n\n- satu\n- dua **tebal** x `k` y");
        d.rich_enter(false);
        d.rich_enter(false);
        ty(&mut d, "> kutip");
        assert!(d.buf.text().ends_with("\n\n> kutip"), "{}", d.buf.text());
        let mut d = doc("teks\n");
        at(&mut d, 0, 0);
        ty(&mut d, "# ");
        assert_eq!(d.buf.text(), "# teks\n");
        let mut d = doc("");
        d.rich_virt(0, "");
        ty(&mut d, "```rust");
        d.rich_enter(false);
        ty(&mut d, "fn");
        d.rich_enter(false);
        ty(&mut d, "x");
        assert_eq!(d.buf.text(), "```rust\nfn\nx\n```");
    }

    #[test]
    fn styles_and_selection() {
        let mut d = doc("satu dua tiga\n\nempat\n");
        at(&mut d, 0, 8);
        d.rich.anchor.1 = 5;
        d.rich_style(md::BOLD);
        assert_eq!(d.buf.text(), "satu **dua** tiga\n\nempat\n");
        assert_eq!(d.rich_copy(), "**dua**");
        d.rich_style(md::BOLD);
        assert_eq!(d.buf.text(), "satu dua tiga\n\nempat\n");
        d.rich_link("http://a b");
        assert_eq!(d.buf.text(), "satu [dua](<http://a b>) tiga\n\nempat\n");
        d.rich_undo(true);
        // lintas blok
        let ls = d.rich_leaves();
        d.rich_focus(ls[0].inner.start, 5, false);
        d.rich_focus(ls[1].inner.start, 2, true);
        assert_eq!(d.rich_copy(), "dua tiga\n\nem");
        d.rich_text("Z", true);
        assert_eq!(d.buf.text(), "satu Zpat\n");
        d.rich_paste("# A\n\nisi");
        assert!(d.buf.text().contains("# A\n\nisi"), "{}", d.buf.text());
    }

    #[test]
    fn tables() {
        let mut d = doc("| a | b |\n|---|---|\n| 1 | 2 |\n");
        at(&mut d, 2, 0);
        assert!(d.rich_table(0));
        ty(&mut d, "x|y");
        assert_eq!(d.buf.text(), "| a | b |\n|---|---|\n| 1 | 2 |\n| x\\|y |  |\n");
        assert!(d.rich_table(2));
        assert_eq!(d.view.tree.blocks.len(), 1);
        let Kind::Table { at, .. } = &d.view.tree.blocks[0].kind else { panic!() };
        assert_eq!(at[0].len(), 3);
        assert!(d.rich_table(3));
        assert!(d.rich_table(1));
        let Kind::Table { at, .. } = &d.view.tree.blocks[0].kind else { panic!() };
        assert_eq!((at.len(), at[0].len()), (2, 2));
    }

    /// Ketik, hapus, Enter acak: tidak boleh panic dan isi lain tetap ada.
    #[test]
    fn fuzz() {
        let src = "---\na: b\n---\n\n# J *m*\n\np **x** `y` :rocket: [l](u)\n\n> k\n> l\n\n- a\n  - b\n    c\n- [ ] t\n\n1. x\n\n   y\n\n| a | b |\n|--|--|\n| c | |\n\n```js\nkode\n```\n\n![g](x.png)\n\n<details>\n<summary>s</summary>\n\nisi\n\n</details>\n\nÉ日本 akhir[^1]\n\n[^1]: kaki\n";
        let mut r = 12345u64;
        let mut rnd = |n: usize| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r % n.max(1) as u64) as usize
        };
        for _ in 0..60 {
            let mut d = doc(src);
            for _ in 0..40 {
                let ls = d.rich_leaves();
                if !d.rich.active() || rnd(6) == 0 {
                    if ls.is_empty() {
                        d.rich_virt(0, "");
                    } else {
                        let l = &ls[rnd(ls.len())];
                        let (s, i) = (l.inner.start, rnd(l.cells.len() + 1));
                        d.rich_focus(s, i, rnd(5) == 0);
                    }
                }
                match rnd(16) {
                    0 => d.rich_enter(false),
                    1 => d.rich_enter(true),
                    2 | 3 => d.rich_backspace(rnd(2) == 0),
                    4 => d.rich_delete(rnd(2) == 0),
                    5 => d.rich_indent(rnd(2) == 0),
                    6 => d.rich_style([md::BOLD, md::ITALIC, md::CODE, md::STRIKE][rnd(4)]),
                    7 => d.rich_paste(["x", "a\n\nb", "- q\n- r", "**t**"][rnd(4)]),
                    8 => d.rich_cell(1, 0),
                    9 => d.rich_undo(rnd(3) > 0),
                    10 => {
                        let t = d.vertical(rnd(2) == 0);
                        d.go(t, rnd(3) == 0)
                    }
                    11 => {
                        let t = d.step(if rnd(2) == 0 { 1 } else { -1 }, rnd(2) == 0);
                        d.go(t, rnd(3) == 0)
                    }
                    12 => {
                        d.rich_table(rnd(4) as u8);
                    }
                    k => ty(&mut d, ["a", " ", "é*", "#"][k - 13 + rnd(2)]),
                }
                d.rich_sync();
            }
        }
    }
}
