//! Konversi PDF ber-teks menjadi Markdown. Gambar diambil dari sumber PDF ke folder assets.
use crate::i18n::{tr, trf};
pub mod font;
pub mod image;
pub mod interp;

use crate::assets::Assets;
use interp::{Ch, Interp};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::{collections::HashMap, path::Path};

// ---- pembantu akses objek

pub(crate) fn res<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map(|x| x.1).unwrap_or(o)
}
pub(crate) fn num(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r as f64),
        _ => None,
    }
}
pub(crate) fn dict<'a>(doc: &'a Document, d: &'a Dictionary, k: &[u8]) -> Option<&'a Dictionary> {
    match res(doc, d.get(k).ok()?) {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}
pub(crate) fn arr<'a>(doc: &'a Document, d: &'a Dictionary, k: &[u8]) -> Option<&'a Vec<Object>> {
    res(doc, d.get(k).ok()?).as_array().ok()
}
pub(crate) fn int(doc: &Document, d: &Dictionary, k: &[u8]) -> Option<i64> {
    num(res(doc, d.get(k).ok()?)).map(|v| v as i64)
}
pub(crate) fn name(doc: &Document, d: &Dictionary, k: &[u8]) -> Option<String> {
    res(doc, d.get(k).ok()?).as_name().ok().map(|n| String::from_utf8_lossy(n).into_owned())
}
pub(crate) fn stream<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Stream> {
    res(doc, o).as_stream().ok()
}

// ---- opsi & hasil

#[derive(Clone)]
pub struct Options {
    pub images: bool,
    pub drop_headers: bool,
    pub page_breaks: bool,
    pub password: Option<String>,
    /// halaman (mulai 1); kosong = semua
    pub pages: Vec<u32>,
}
impl Default for Options {
    fn default() -> Self {
        Options { images: true, drop_headers: true, page_breaks: false, password: None, pages: vec![] }
    }
}

#[derive(Debug, Default)]
pub struct Output {
    pub markdown: String,
    pub pages: usize,
    pub images: usize,
    pub warnings: Vec<String>,
}

/// "1-3, 7" -> [1,2,3,7]
pub fn parse_pages(s: &str) -> Result<Vec<u32>, String> {
    let mut v = Vec::new();
    for p in s.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let bad = || trf("invalid page range: {0}", &[&p]);
        let (a, b) = p.split_once('-').unwrap_or((p, p));
        let (a, b): (u32, u32) = (a.trim().parse().map_err(|_| bad())?, b.trim().parse().map_err(|_| bad())?);
        if a == 0 || b < a || b - a > 100_000 {
            return Err(bad());
        }
        v.extend(a..=b);
    }
    v.sort();
    v.dedup();
    Ok(v)
}

// ---- tata letak

#[derive(Clone, Debug)]
struct Run {
    text: String,
    bold: bool,
    italic: bool,
    mono: bool,
    link: Option<usize>,
}
#[derive(Clone, Debug)]
struct Seg {
    x0: f64,
    x1: f64,
    y: f64,
    size: f64,
    runs: Vec<Run>,
}
impl Seg {
    fn plain(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
    fn all(&self, f: impl Fn(&Run) -> bool) -> bool {
        self.runs.iter().filter(|r| !r.text.trim().is_empty()).all(f)
    }
}
#[derive(Clone, Debug)]
enum Item {
    Text(Seg),
    Img(String),
}
#[derive(Clone, Debug)]
struct Bx {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    it: Item,
}

fn build_segs(chars: Vec<Ch>) -> Vec<Seg> {
    struct L {
        y: f64,
        size: f64,
        ch: Vec<Ch>,
    }
    let mut order: Vec<Ch> = chars;
    // huruf besar dahulu agar superskrip menempel ke baris induknya
    order.sort_by(|a, b| b.size.total_cmp(&a.size).then(a.y.total_cmp(&b.y)));
    let mut lines: Vec<L> = Vec::new();
    for c in order {
        let hit = lines.iter_mut().filter_map(|l| {
            let dy = c.y - l.y;
            let same = c.size > 0.8 * l.size && dy.abs() < 0.25 * l.size;
            let script = c.size <= 0.8 * l.size && dy > -0.6 * l.size && dy < 0.25 * l.size && l.ch.iter().any(|k| c.x > k.x - l.size * 0.5 && c.x < k.x1 + l.size * 0.6);
            (same || script).then_some((dy.abs(), l))
        });
        match hit.min_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((_, l)) => l.ch.push(c),
            None => lines.push(L { y: c.y, size: c.size, ch: vec![c] }),
        }
    }
    let mut out = Vec::new();
    for mut l in lines {
        l.ch.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut kept: Vec<Ch> = Vec::with_capacity(l.ch.len());
        for c in l.ch {
            // tebal palsu: huruf sama dicetak dua kali nyaris bertumpuk
            let dup = kept.iter().rev().take(3).any(|k| k.text == c.text && (k.x - c.x).abs() < 0.12 * c.size && (k.y - c.y).abs() < 0.12 * c.size && c.text != " ");
            if !dup {
                kept.push(c);
            }
        }
        let mut cur: Option<Seg> = None;
        let mut endx = 0.0;
        let mut pending_space = false;
        for c in kept {
            if c.text.trim().is_empty() {
                if cur.is_some() {
                    pending_space = true;
                }
                continue;
            }
            let gap = c.x - endx;
            if cur.is_some() && gap > 1.3 * l.size.min(c.size * 1.4) {
                out.extend(cur.take());
                pending_space = false;
            }
            match &mut cur {
                None => {
                    cur = Some(Seg { x0: c.x, x1: c.x1, y: c.y, size: c.size, runs: vec![Run { text: c.text, bold: c.bold, italic: c.italic, mono: c.mono, link: c.link }] });
                    pending_space = false;
                }
                Some(s) => {
                    let sp = (pending_space && gap > 0.05 * c.size) || gap > 0.17 * c.size.min(l.size);
                    pending_space = false;
                    s.x1 = s.x1.max(c.x1);
                    // tanda butir sering memakai ukuran berbeda dari teksnya
                    let mark_only = s.runs.len() == 1 && s.runs[0].text.chars().all(|k| !k.is_alphanumeric());
                    if c.size > s.size * 1.05 || mark_only {
                        s.size = c.size;
                        s.y = c.y;
                    }
                    let r = s.runs.last_mut().unwrap();
                    if (r.bold, r.italic, r.mono, r.link) == (c.bold, c.italic, c.mono, c.link) {
                        if sp {
                            r.text.push(' ');
                        }
                        r.text += &c.text;
                    } else {
                        if sp {
                            r.text.push(' ');
                        }
                        s.runs.push(Run { text: c.text, bold: c.bold, italic: c.italic, mono: c.mono, link: c.link });
                    }
                }
            }
            endx = c.x1;
        }
        out.extend(cur);
    }
    out
}

/// Potong XY rekursif: kolom dahulu, lalu celah horizontal terbesar.
fn xycut(mut b: Vec<Bx>, out: &mut Vec<Vec<Bx>>, depth: usize) {
    if b.len() <= 1 || depth > 60 {
        if !b.is_empty() {
            out.push(b);
        }
        return;
    }
    // celah vertikal
    let mut ix: Vec<(f64, f64)> = b.iter().map(|k| (k.x0, k.x1)).collect();
    ix.sort_by(|a, c| a.0.total_cmp(&c.0));
    let mut end = ix[0].1;
    let mut best: Option<(f64, f64)> = None;
    for k in &ix[1..] {
        if k.0 > end {
            let g = k.0 - end;
            if best.map(|v| g > v.0).unwrap_or(true) {
                best = Some((g, (k.0 + end) / 2.0));
            }
        }
        end = end.max(k.1);
    }
    if let Some((g, x)) = best {
        let side = |left: bool| -> (usize, f64, f64, f64) {
            let s: Vec<&Bx> = b.iter().filter(|k| ((k.x0 + k.x1) / 2.0 < x) == left).collect();
            let t: Vec<usize> = s.iter().filter_map(|k| if let Item::Text(t) = &k.it { Some(t.plain().chars().count()) } else { None }).collect();
            let avg = t.iter().sum::<usize>() as f64 / t.len().max(1) as f64;
            (t.len(), avg, s.iter().map(|k| k.y0).fold(f64::MAX, f64::min), s.iter().map(|k| k.y1).fold(f64::MIN, f64::max))
        };
        let (l, r) = (side(true), side(false));
        let overlap = l.3.min(r.3) - l.2.max(r.2);
        if g > 6.0 && l.0 >= 3 && r.0 >= 3 && l.1 >= 18.0 && r.1 >= 18.0 && overlap > 0.0 {
            let (a, c): (Vec<Bx>, Vec<Bx>) = b.into_iter().partition(|k| (k.x0 + k.x1) / 2.0 < x);
            xycut(a, out, depth + 1);
            xycut(c, out, depth + 1);
            return;
        }
    }
    b.sort_by(|a, c| a.y0.total_cmp(&c.y0));
    let mut end = b[0].y1;
    let mut best: Option<(f64, usize)> = None;
    for (i, k) in b.iter().enumerate().skip(1) {
        let g = k.y0 - end;
        if g > 0.5 && best.map(|v| g > v.0 + 0.1).unwrap_or(true) {
            best = Some((g, i));
        }
        end = end.max(k.y1);
    }
    // hanya berguna memisah bila ada kemungkinan kolom di salah satu sisi
    let multi = b.iter().enumerate().any(|(i, k)| b[i + 1..].iter().take_while(|m| m.y0 < k.y1).any(|m| m.y0 < k.y1 - 1.0 && k.y0 < m.y1 - 1.0 && (m.x0 > k.x1 || k.x0 > m.x1)));
    if let (Some((g, i)), true) = (best, multi) {
        let sz = b.iter().filter_map(|k| if let Item::Text(t) = &k.it { Some(t.size) } else { None }).fold(0.0, f64::max).max(6.0);
        if g > 0.45 * sz && b.len() > 6 {
            let t = b.split_off(i);
            xycut(b, out, depth + 1);
            xycut(t, out, depth + 1);
            return;
        }
    }
    out.push(b);
}

struct Row {
    y: f64,
    size: f64,
    segs: Vec<Seg>,
}

enum El {
    Row(Row),
    Img(String),
    /// batas kelompok: tepi kiri/kanan
    Group(f64, f64),
}

fn elements(groups: Vec<Vec<Bx>>) -> Vec<El> {
    let mut v = Vec::new();
    let mut prev: Option<(f64, f64, f64)> = None;
    for g in groups {
        let l = g.iter().map(|k| k.x0).fold(f64::MAX, f64::min);
        let r = g.iter().map(|k| k.x1).fold(f64::MIN, f64::max);
        let top = g.iter().map(|k| k.y0).fold(f64::MAX, f64::min);
        let bottom = g.iter().map(|k| k.y1).fold(f64::MIN, f64::max);
        // potongan horizontal dalam kolom yang sama: pertahankan tepi bersama
        let (gl, gr) = match prev {
            Some((pl, pr, pb)) if top >= pb - 1.0 && l < pr && r > pl => (pl.min(l), pr.max(r)),
            _ => (l, r),
        };
        prev = Some((gl, gr, bottom));
        v.push(El::Group(gl, gr));
        let mut g = g;
        g.sort_by(|a, b| a.y1.total_cmp(&b.y1));
        for k in g {
            match k.it {
                Item::Img(u) => v.push(El::Img(u)),
                Item::Text(s) => match v.last_mut() {
                    Some(El::Row(r)) if (r.y - s.y).abs() < 0.4 * r.size.min(s.size) => {
                        r.size = r.size.max(s.size);
                        r.segs.push(s);
                    }
                    _ => v.push(El::Row(Row { y: s.y, size: s.size, segs: vec![s] })),
                },
            }
        }
    }
    for e in &mut v {
        if let El::Row(r) = e {
            r.segs.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            // tanda butir/nomor yang terpisah tab: satukan dengan isinya
            if r.segs.len() == 2 {
                let t = r.segs[0].plain();
                let t = t.trim();
                let dot = t.chars().count() == 1 && (bullet(t).is_some() || matches!(t, "-" | "–" | "o" | "§" | "*"));
                let numb = t.len() <= 4 && t.ends_with(['.', ')']) && t[..t.len() - 1].chars().all(|c| c.is_ascii_digit()) && t.len() > 1;
                if (dot || numb) && r.segs[1].x0 - r.segs[0].x1 < 5.0 * r.size {
                    let b = r.segs.pop().unwrap();
                    let a = &mut r.segs[0];
                    let l = a.runs.last_mut().unwrap();
                    l.text = format!("{} ", l.text.trim_end());
                    a.x1 = b.x1;
                    a.size = b.size;
                    a.runs.extend(b.runs);
                }
            }
        }
    }
    v
}

// ---- Markdown

fn esc(t: &str, start: bool) -> String {
    let mut o = String::with_capacity(t.len() + 8);
    let cs: Vec<char> = t.chars().collect();
    for (i, &c) in cs.iter().enumerate() {
        let word = |k: Option<&char>| k.map(|c| c.is_alphanumeric()).unwrap_or(false);
        let e = match c {
            '\\' | '`' | '*' => true,
            '_' => !(word(i.checked_sub(1).and_then(|j| cs.get(j))) && word(cs.get(i + 1))),
            '[' => cs[i..].contains(&']') && t.contains("]("),
            '<' => cs.get(i + 1).map(|n| n.is_ascii_alphabetic() || *n == '/' || *n == '!').unwrap_or(false),
            '#' | '>' => start && i == 0,
            '+' | '-' => start && i == 0 && cs.get(1) == Some(&' '),
            '~' => cs.get(i + 1) == Some(&'~'),
            _ => false,
        };
        if e {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

fn fmt_runs(runs: &[Run], links: &[String], heading: bool, start: bool) -> String {
    // gabungkan run bergaya sama
    let mut v: Vec<Run> = Vec::new();
    for r in runs {
        match v.last_mut() {
            Some(l) if (l.bold, l.italic, l.mono, l.link) == (r.bold, r.italic, r.mono, r.link) => l.text += &r.text,
            _ => v.push(r.clone()),
        }
    }
    let mut o = String::new();
    for (i, r) in v.iter().enumerate() {
        let t = r.text.trim();
        let lead = &r.text[..r.text.len() - r.text.trim_start().len()];
        let trail = if t.is_empty() { "" } else { &r.text[r.text.trim_end().len()..] };
        o += lead;
        if t.is_empty() {
            continue;
        }
        let only_punct = t.chars().all(|c| !c.is_alphanumeric());
        let mut s = if r.mono && !only_punct && !t.contains('`') { format!("`{t}`") } else { esc(t, start && i == 0) };
        if r.italic && !only_punct {
            s = format!("*{s}*");
        }
        if r.bold && !heading && !only_punct {
            s = format!("**{s}**");
        }
        if let Some(l) = r.link.and_then(|k| links.get(k)) {
            let u = l.replace(' ', "%20").replace('(', "%28").replace(')', "%29");
            s = if t == l { format!("<{l}>") } else { format!("[{s}]({u})") };
        }
        o += &s;
        o += trail;
    }
    o
}

/// Titik-titik daftar isi diringkas.
fn leaders(t: &str) -> String {
    use std::sync::OnceLock;
    static R: OnceLock<regex::Regex> = OnceLock::new();
    R.get_or_init(|| regex::Regex::new(r"\s*(?:\.\s?){5,}\s*").unwrap()).replace_all(t, " … ").trim().to_string()
}

fn bullet(t: &str) -> Option<usize> {
    let mut it = t.char_indices();
    let (_, c) = it.next()?;
    let n = c.len_utf8();
    let rest = &t[n..];
    let sp = rest.starts_with(' ');
    match c {
        '•' | '●' | '▪' | '■' | '◦' | '‣' | '○' | '➢' | '❖' | '❑' | '✓' | '\u{f0b7}' => Some(n + rest.len() - rest.trim_start().len()),
        '-' | '–' | '—' | '*' | 'o' | '§' if sp && rest.trim().len() > 1 => Some(n + rest.len() - rest.trim_start().len()),
        _ => None,
    }
}
fn numbered(t: &str) -> Option<(String, usize)> {
    let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if d == 0 || d > 3 {
        return None;
    }
    let r = &t[d..];
    if (r.starts_with(". ") || r.starts_with(") ")) && r.len() > 2 {
        return Some((format!("{}.", &t[..d]), d + 2));
    }
    None
}

fn skip_chars(runs: &[Run], mut n: usize) -> Vec<Run> {
    let mut o = Vec::new();
    for r in runs {
        if n >= r.text.len() {
            n -= r.text.len();
            continue;
        }
        let mut r = r.clone();
        r.text = r.text[n..].to_string();
        n = 0;
        o.push(r);
    }
    if let Some(f) = o.first_mut() {
        f.text = f.text.trim_start().to_string();
    }
    o
}

fn join_lines(a: &mut Vec<Run>, b: &[Run]) {
    let at: String = a.iter().map(|r| r.text.as_str()).collect();
    let bt: String = b.iter().map(|r| r.text.as_str()).collect();
    let last = at.trim_end().rsplit(|c: char| c.is_whitespace()).next().unwrap_or("").to_string();
    let next = bt.trim_start().split(|c: char| c.is_whitespace()).next().unwrap_or("").to_string();
    let mut glue = " ";
    if let Some(stem) = last.strip_suffix('-') {
        let nl = next.chars().next().map(|c| c.is_lowercase()).unwrap_or(false);
        if nl && stem.chars().last().map(|c| c.is_alphabetic()).unwrap_or(false) {
            glue = "";
            // kata ulang Indonesia (anak-\nanak) dan kata majemuk bertanda hubung dipertahankan
            let nw: String = next.chars().take_while(|c| c.is_alphabetic()).collect();
            let keep = nw.to_lowercase().starts_with(&stem.to_lowercase()) || stem.contains('-');
            if !keep {
                if let Some(r) = a.last_mut() {
                    let k = r.text.trim_end().len();
                    r.text.truncate(k.saturating_sub(1));
                }
            }
        } else if stem.is_empty() {
            glue = " ";
        } else {
            glue = "";
        }
    }
    if let Some(r) = a.last_mut() {
        let k = r.text.trim_end().len();
        r.text.truncate(k);
        r.text += glue;
    }
    a.extend(b.iter().cloned());
}

struct Style {
    body: f64,
    /// ukuran judul (dibulatkan 0.5) -> level
    heads: Vec<f64>,
}
impl Style {
    fn level(&self, size: f64) -> Option<usize> {
        let q = (size * 2.0).round() / 2.0;
        if q < self.body * 1.12 {
            return None;
        }
        self.heads.iter().position(|h| (h - q).abs() < 0.26).map(|i| (i + 1).min(6))
    }
}

fn render(els: &[El], st: &Style, links: &[String], o: &mut String) {
    let para = |o: &mut String, s: &str| {
        let s = s.trim();
        if !s.is_empty() {
            while !o.is_empty() && !o.ends_with("\n\n") {
                o.push('\n');
            }
            o.push_str(s);
            o.push_str("\n\n");
        }
    };
    let (mut gl, mut gr) = (0.0, 0.0);
    let mut list_x: Vec<f64> = Vec::new();
    let mut i = 0;
    while i < els.len() {
        match &els[i] {
            El::Group(l, r) => {
                (gl, gr) = (*l, *r);
                i += 1;
            }
            El::Img(u) => {
                para(o, &format!("![]({u})"));
                i += 1;
            }
            El::Row(_) => {
                if let Some(n) = table(els, i, links, o) {
                    i = n;
                    list_x.clear();
                    continue;
                }
                let row = |k: usize| if let Some(El::Row(r)) = els.get(k) { Some(r) } else { None };
                let r = row(i).unwrap();
                let runs_of = |r: &Row| -> Vec<Run> {
                    let mut v: Vec<Run> = Vec::new();
                    for s in &r.segs {
                        if let Some(l) = v.last_mut() {
                            l.text.push(' ');
                        }
                        v.extend(s.runs.iter().cloned());
                    }
                    v
                };
                let x0 = |r: &Row| r.segs[0].x0;
                let x1 = |r: &Row| r.segs.last().unwrap().x1;
                let mono = |r: &Row| r.segs.iter().all(|s| s.all(|k| k.mono));
                let gap_ok = |a: &Row, b: &Row, f: f64| b.y - a.y < f * a.size.max(b.size) && b.y > a.y - 1.0;

                // blok kode
                if mono(r) {
                    let mut j = i;
                    while row(j + 1).map(|n| mono(n) && gap_ok(row(j).unwrap(), n, 2.2)).unwrap_or(false) {
                        j += 1;
                    }
                    if j > i {
                        let left = (i..=j).filter_map(row).map(x0).fold(f64::MAX, f64::min);
                        let cw = {
                            let s = &r.segs[0];
                            ((s.x1 - s.x0) / s.plain().chars().count().max(1) as f64).max(1.0)
                        };
                        let mut code = String::new();
                        for k in i..=j {
                            let rr = row(k).unwrap();
                            let mut line = String::new();
                            for s in &rr.segs {
                                let col = ((s.x0 - left) / cw).round() as usize;
                                while line.chars().count() < col {
                                    line.push(' ');
                                }
                                line += &s.plain();
                            }
                            if k > i && rr.y - row(k - 1).unwrap().y > 1.7 * rr.size {
                                code.push('\n');
                            }
                            code += line.trim_end();
                            code.push('\n');
                        }
                        para(o, &format!("```\n{code}```"));
                        i = j + 1;
                        continue;
                    }
                }

                let text: String = runs_of(r).iter().map(|x| x.text.as_str()).collect();
                // judul
                if let Some(lv) = st.level(r.size) {
                    if text.chars().any(|c| c.is_alphanumeric()) && bullet(text.trim_start()).is_none() {
                        let mut runs = runs_of(r);
                        let mut j = i;
                        while let Some(n) = row(j + 1) {
                            if (n.size - r.size).abs() < 0.3 && gap_ok(row(j).unwrap(), n, 1.6) && n.segs.len() == 1 && numbered(&n.segs[0].plain()).is_none() {
                                join_lines(&mut runs, &runs_of(n));
                                j += 1;
                            } else {
                                break;
                            }
                        }
                        let t = fmt_runs(&runs, links, true, false);
                        if t.chars().count() < 250 {
                            para(o, &format!("{} {}", "#".repeat(lv), t.trim()));
                            list_x.clear();
                            i = j + 1;
                            continue;
                        }
                    }
                }

                // paragraf / daftar
                let first = text.trim_start().to_string();
                let bl = bullet(&first);
                let nm = numbered(&first);
                let is_list = bl.is_some() || nm.is_some();
                let mut runs = runs_of(r);
                if let Some(k) = bl {
                    runs = skip_chars(&runs, k);
                } else if let Some((_, k)) = &nm {
                    runs = skip_chars(&runs, *k);
                }
                let all_bold = |r: &Row| r.segs.iter().all(|s| s.all(|k| k.bold));
                let mut j = i;
                // tepi teks isi butir (setelah tanda)
                let body_x = if is_list { row(i + 1).filter(|n| x0(n) > x0(r) + 2.0 && gap_ok(r, n, 1.7)).map(x0) } else { None };
                while let Some(n) = row(j + 1) {
                    let c = row(j).unwrap();
                    let nt: String = runs_of(n).iter().map(|x| x.text.as_str()).collect();
                    let nt = nt.trim_start();
                    if !gap_ok(c, n, 1.62) || (n.size - c.size).abs() > 0.12 * c.size || st.level(n.size).is_some() || bullet(nt).is_some() || numbered(nt).is_some() || n.segs.len() > 1 && c.segs.len() > 1 {
                        break;
                    }
                    if all_bold(c) != all_bold(n) && (all_bold(c) || all_bold(n)) && x1(c) < gr - 4.0 * c.size {
                        break;
                    }
                    if mono(n) != mono(c) {
                        break;
                    }
                    if let Some(bx) = body_x {
                        if x0(n) < bx - 2.5 {
                            break;
                        }
                    } else {
                        let indent = x0(n) - x0(c);
                        // indentasi baris pertama paragraf baru
                        if indent > 0.8 * n.size && x0(c) < gl + 2.0 {
                            break;
                        }
                        // baris sebelumnya berakhir pendek dan selesai
                        let end = runs_of(c).last().map(|r| r.text.trim_end().to_string()).unwrap_or_default();
                        let short = x1(c) < gr - 0.18 * (gr - gl);
                        if short && end.ends_with(['.', '!', '?', ':', ';']) {
                            break;
                        }
                        // daftar baris pendek (alamat, puisi): baris berikut muat di baris ini
                        let fw = n.segs[0].runs.first().map(|r| r.text.split(' ').next().unwrap_or("").chars().count()).unwrap_or(0) as f64 * n.size * 0.5;
                        if x1(c) + fw + 3.0 * c.size < gr && short && nt.chars().next().map(|c| c.is_uppercase() || c.is_ascii_digit()).unwrap_or(false) {
                            break;
                        }
                    }
                    join_lines(&mut runs, &runs_of(n));
                    j += 1;
                }
                if is_list {
                    let x = x0(r);
                    while list_x.last().map(|l| *l > x + 3.0).unwrap_or(false) {
                        list_x.pop();
                    }
                    if list_x.last().map(|l| x > *l + 3.0).unwrap_or(true) {
                        list_x.push(x);
                    }
                    let pad = "    ".repeat(list_x.len().min(6) - 1);
                    let mark = nm.map(|n| n.0).filter(|_| bl.is_none()).unwrap_or("-".into());
                    let t = fmt_runs(&runs, links, false, false);
                    // butir berurutan rapat
                    let tail = o.trim_end().rsplit('\n').next().unwrap_or("").trim_start();
                    if tail.starts_with("- ") || numbered(tail).is_some() {
                        let k = o.trim_end().len();
                        o.truncate(k);
                        o.push('\n');
                    }
                    if !o.is_empty() && !o.ends_with('\n') {
                        o.push('\n');
                    }
                    o.push_str(&format!("{pad}{mark} {}\n\n", t.trim()));
                } else {
                    list_x.clear();
                    let t = leaders(&fmt_runs(&runs, links, false, true));
                    // kalimat terpotong batas kelompok/halaman
                    let lower = t.trim_start().chars().next().map(|c| c.is_lowercase()).unwrap_or(false);
                    let body = o.trim_end();
                    let last = body.rsplit("\n\n").next().unwrap_or("");
                    let open = body.chars().last().map(|c| c.is_alphanumeric() || matches!(c, ',' | '-')).unwrap_or(false);
                    if lower && open && !last.starts_with(['#', '|', '`', '!', '>', '<', '-']) && numbered(last).is_none() && last.chars().count() > 40 {
                        let k = body.len();
                        o.truncate(k);
                        if o.ends_with('-') {
                            o.pop();
                        } else {
                            o.push(' ');
                        }
                        o.push_str(t.trim());
                        o.push_str("\n\n");
                    } else {
                        para(o, &t);
                    }
                }
                i = j + 1;
            }
        }
    }
}

/// Deteksi tabel mulai elemen i; kembalikan indeks setelahnya.
fn table(els: &[El], i: usize, links: &[String], o: &mut String) -> Option<usize> {
    let row = |k: usize| if let Some(El::Row(r)) = els.get(k) { Some(r) } else { None };
    let first = row(i)?;
    if first.segs.len() < 2 {
        return None;
    }
    let mut j = i + 1;
    let mut rows: Vec<&Row> = vec![first];
    loop {
        // batas kelompok di tengah tabel boleh dilewati
        let mut k = j;
        while matches!(els.get(k), Some(El::Group(..))) {
            k += 1;
        }
        let Some(r) = row(k) else { break };
        let c = rows.last().unwrap();
        if r.y - c.y > 3.6 * r.size || r.y < c.y {
            break;
        }
        let left = rows.iter().map(|q| q.segs[0].x0).fold(f64::MAX, f64::min);
        let right = rows.iter().map(|q| q.segs.last().unwrap().x1).fold(f64::MIN, f64::max);
        if r.segs.len() < 2 {
            let s = &r.segs[0];
            // sambungan sel: tidak melintasi dua kolom dan di dalam lebar tabel
            let cols = columns(&rows);
            let hit = cols.iter().filter(|c| s.x0 < c.1 + 1.0 && s.x1 > c.0 - 1.0).count();
            let near = r.y - c.y < 1.5 * r.size;
            if !(hit == 1 && near && s.x0 >= left - 3.0 && s.x1 <= right + 30.0) {
                break;
            }
            // paragraf setelah tabel: menempel ke kolom pertama dan lebar
            if s.x1 - s.x0 > 0.5 * (right - left) {
                break;
            }
        }
        rows.push(r);
        j = k + 1;
    }
    // baris tunggal di ekor bukan bagian tabel kecuali dekat
    let multi = rows.iter().filter(|r| r.segs.len() >= 2).count();
    if multi < 2 {
        return None;
    }
    let cols = columns(&rows);
    if cols.len() < 2 || cols.len() > 24 {
        return None;
    }
    // tiap baris: paling banyak satu segmen per kolom pada mayoritas baris
    let ok = rows.iter().filter(|r| r.segs.len() <= cols.len()).count();
    let filled: usize = rows.iter().filter(|r| r.segs.len() >= 2).map(|r| r.segs.len()).sum();
    if ok * 10 < rows.len() * 8 || (filled as f64) < 0.45 * (multi * cols.len()) as f64 {
        return None;
    }
    let mut grid: Vec<Vec<String>> = Vec::new();
    let mut prev: Option<&Row> = None;
    let typical = {
        let mut g: Vec<f64> = rows.windows(2).map(|w| w[1].y - w[0].y).collect();
        g.sort_by(f64::total_cmp);
        g.get(g.len() / 2).copied().unwrap_or(0.0)
    };
    for r in &rows {
        let mut cells = vec![String::new(); cols.len()];
        for s in &r.segs {
            let mid = (s.x0 + s.x1) / 2.0;
            let c = cols.iter().position(|c| mid >= c.0 - 0.5 && mid <= c.1 + 0.5).unwrap_or_else(|| {
                let d = |c: &(f64, f64)| (mid - (c.0 + c.1) / 2.0).abs();
                (0..cols.len()).min_by(|a, b| d(&cols[*a]).total_cmp(&d(&cols[*b]))).unwrap()
            });
            let t = fmt_runs(&s.runs, links, false, false);
            let t = t.trim().replace('|', "\\|");
            if !cells[c].is_empty() {
                cells[c].push(' ');
            }
            cells[c] += &t;
        }
        // lanjutan sel: kolom pertama kosong dan jarak lebih rapat dari antarbaris biasa
        let cont = prev.map(|p| cells[0].is_empty() && r.y - p.y < 1.45 * r.size && (r.segs.len() < 2 || r.y - p.y < 0.8 * typical)).unwrap_or(false);
        prev = Some(r);
        match grid.last_mut() {
            Some(l) if cont => {
                for (a, b) in l.iter_mut().zip(cells) {
                    if !b.is_empty() {
                        if !a.is_empty() {
                            a.push(' ');
                        }
                        *a += &b;
                    }
                }
            }
            _ => grid.push(cells),
        }
    }
    if grid.len() < 2 {
        return None;
    }
    while !o.is_empty() && !o.ends_with("\n\n") {
        o.push('\n');
    }
    for (k, r) in grid.iter().enumerate() {
        // kepala tabel GitHub sudah tebal
        let cell = |c: &String| if k == 0 { c.strip_prefix("**").and_then(|x| x.strip_suffix("**")).filter(|x| !x.contains("**")).unwrap_or(c).to_string() } else { c.clone() };
        o.push_str(&format!("| {} |\n", r.iter().map(cell).collect::<Vec<_>>().join(" | ")));
        if k == 0 {
            o.push_str(&format!("|{}\n", " --- |".repeat(cols.len())));
        }
    }
    o.push('\n');
    Some(j)
}

fn columns(rows: &[&Row]) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = rows.iter().filter(|r| r.segs.len() >= 2).flat_map(|r| r.segs.iter().map(|s| (s.x0, s.x1))).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut c: Vec<(f64, f64)> = Vec::new();
    for s in v {
        match c.last_mut() {
            Some(l) if s.0 < l.1 + 1.0 => l.1 = l.1.max(s.1),
            _ => c.push(s),
        }
    }
    c
}

// ---- utama

pub fn convert(path: &Path, assets: &mut Assets, opt: &Options, progress: &mut dyn FnMut(usize, usize) -> bool) -> Result<Output, String> {
    let doc = match &opt.password {
        Some(p) => Document::load_with_password(path, p),
        None => Document::load(path),
    }
    .map_err(|e| match e {
        lopdf::Error::InvalidPassword | lopdf::Error::Decryption(_) => tr("the PDF is password protected").to_string(),
        e => trf("the PDF cannot be read: {0}", &[&e]),
    })?;
    if doc.is_encrypted() {
        return Err(tr("the PDF is password protected").into());
    }
    let pages: Vec<(u32, ObjectId)> = doc.get_pages().into_iter().filter(|(n, _)| opt.pages.is_empty() || opt.pages.contains(n)).collect();
    if pages.is_empty() {
        return Err(tr("no pages selected").into());
    }
    let mut out = Output { pages: pages.len(), ..Default::default() };
    let mut it = Interp::new(&doc);
    let mut cache: HashMap<ObjectId, Option<String>> = HashMap::new();
    let mut all: Vec<(u32, f64, Vec<Bx>, Vec<String>, Vec<String>)> = Vec::new();
    let mut sizes: HashMap<i64, usize> = HashMap::new();
    let (mut scanned, mut unknown, mut failed_img) = (Vec::new(), 0usize, 0usize);

    for (k, (no, id)) in pages.iter().enumerate() {
        if !progress(k, pages.len()) {
            return Err("dibatalkan".into());
        }
        let page = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| it.page(*id))) {
            Ok(Some(p)) => p,
            _ => {
                out.warnings.push(trf("page {0} could not be read", &[no]));
                it = Interp::new(&doc);
                continue;
            }
        };
        unknown += page.unknown;
        let (w, h) = (page.w, page.h);
        let (flat, rot): (Vec<Ch>, Vec<Ch>) = page.chars.into_iter().partition(|c| !c.rotated);
        let mut segs = build_segs(flat);
        // tanda butir yang digambar sebagai bentuk vektor
        for m in &page.marks {
            let cy = (m[1] + m[3]) / 2.0;
            let hit = segs.iter_mut().filter(|s| cy < s.y && cy > s.y - 0.75 * s.size && s.x0 >= m[2] && s.x0 - m[2] < 2.5 * s.size && m[2] - m[0] < 0.7 * s.size).min_by(|a, b| a.x0.total_cmp(&b.x0));
            if let Some(s) = hit {
                if bullet(&s.plain()).is_none() {
                    s.runs.insert(0, Run { text: "• ".into(), bold: false, italic: false, mono: false, link: None });
                    s.x0 = m[0];
                }
            }
        }
        for s in &segs {
            *sizes.entry((s.size * 2.0).round() as i64).or_default() += s.plain().chars().count();
        }
        let has_text = segs.iter().map(|s| s.plain().trim().chars().count()).sum::<usize>() > 3;
        let mut bx: Vec<Bx> = segs.into_iter().map(|s| Bx { x0: s.x0, x1: s.x1, y0: s.y - s.size * 0.75, y1: s.y + s.size * 0.22, it: Item::Text(s) }).collect();
        let mut tail: Vec<String> = Vec::new();
        if opt.images {
            for im in page.imgs {
                let (iw, ih) = (im.x1 - im.x0, im.y1 - im.y0);
                if iw < 8.0 || ih < 8.0 || im.x1 < 0.0 || im.y1 < 0.0 || im.x0 > w || im.y0 > h {
                    continue;
                }
                let px = |n: &[u8], s: &[u8]| im.stream.dict.get(n).or_else(|_| im.stream.dict.get(s)).ok().and_then(|o| num(res(&doc, o))).unwrap_or(0.0);
                if px(b"Width", b"W") < 12.0 || px(b"Height", b"H") < 12.0 {
                    continue;
                }
                let mut make = || -> Option<String> {
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| image::extract(&doc, &im.stream, im.rs)));
                    let (b, e) = r.ok().flatten()?;
                    assets.add(&b, e).ok()
                };
                let url = match im.id {
                    Some(i) => cache.entry(i).or_insert_with(make).clone(),
                    None => make(),
                };
                match url {
                    Some(u) => {
                        // latar sehalaman penuh tidak ikut penataan teks
                        if has_text && iw > 0.9 * w && ih > 0.85 * h {
                            tail.push(u);
                        } else {
                            bx.push(Bx { x0: im.x0, y0: im.y0, x1: im.x1, y1: im.y1, it: Item::Img(u) });
                        }
                    }
                    None => failed_img += 1,
                }
            }
        }
        if !has_text {
            scanned.push(*no);
        }
        // teks miring/tegak lurus: urut aliran, sebagai paragraf terpisah
        let mut rt = String::new();
        let mut last: Option<(f64, f64)> = None;
        for c in rot {
            if let Some((x, y)) = last {
                if (x - c.x).hypot(y - c.y) > 2.2 * c.size {
                    rt.push(' ');
                }
            }
            last = Some((c.x, c.y));
            rt += &c.text;
        }
        let links = page.links;
        let rt = rt.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut extra: Vec<String> = tail.into_iter().map(|u| format!("![]({u})")).collect();
        if rt.chars().filter(|c| c.is_alphanumeric()).count() > 2 {
            extra.push(esc(&rt, true));
        }
        all.push((*no, h, bx, links, extra));
    }

    if opt.drop_headers {
        drop_headers(&mut all);
    }

    // ukuran isi = ukuran dengan karakter terbanyak
    let body = sizes.iter().max_by_key(|e| *e.1).map(|e| *e.0 as f64 / 2.0).unwrap_or(10.0);
    let mut cnt: HashMap<i64, usize> = HashMap::new();
    for p in &all {
        for b in &p.2 {
            if let Item::Text(s) = &b.it {
                let q = (s.size * 2.0).round() as i64;
                if q as f64 / 2.0 >= body * 1.12 {
                    *cnt.entry(q).or_default() += s.plain().chars().count();
                }
            }
        }
    }
    let mut heads: Vec<f64> = cnt.keys().map(|k| *k as f64 / 2.0).collect();
    heads.sort_by(|a, b| b.total_cmp(a));
    // gabungkan ukuran yang nyaris sama
    let mut lv: Vec<f64> = Vec::new();
    for h in heads {
        if lv.last().map(|l: &f64| l - h > 0.26).unwrap_or(true) {
            lv.push(h);
        }
    }
    let st = Style { body, heads: lv };

    let total = all.len();
    let mut md = String::new();
    for (k, (_, _, bx, links, extra)) in all.into_iter().enumerate() {
        let mut g = Vec::new();
        xycut(bx, &mut g, 0);
        let els = elements(g);
        for e in extra {
            while !md.is_empty() && !md.ends_with("\n\n") {
                md.push('\n');
            }
            md += &e;
            md += "\n\n";
        }
        render(&els, &st, &links, &mut md);
        if opt.page_breaks && k + 1 < total {
            while !md.is_empty() && !md.ends_with("\n\n") {
                md.push('\n');
            }
            md += "---\n\n";
        }
    }
    out.images = assets.written.len();
    if !scanned.is_empty() {
        let l: Vec<String> = scanned.iter().take(12).map(|n| n.to_string()).collect();
        out.warnings.push(trf("pages without a text layer (scans), only their images were taken: {0}", &[&format!("{}{}", l.join(", "), if scanned.len() > 12 { ", …" } else { "" })]));
    }
    if unknown > 0 {
        out.warnings.push(trf("{0} characters have no Unicode mapping in the PDF", &[&unknown]));
    }
    if failed_img > 0 {
        out.warnings.push(trf("{0} images could not be extracted", &[&failed_img]));
    }
    out.markdown = md.trim_end().to_string() + "\n";
    Ok(out)
}

/// Buang kepala/kaki halaman yang berulang dan nomor halaman.
fn drop_headers(all: &mut [(u32, f64, Vec<Bx>, Vec<String>, Vec<String>)]) {
    if all.len() < 3 {
        return;
    }
    let sig = |b: &Bx, h: f64| -> Option<String> {
        if b.y1 > 0.09 * h && b.y0 < 0.91 * h {
            return None;
        }
        let pos = if b.y0 < h / 2.0 { 'a' } else { 'b' };
        match &b.it {
            Item::Text(s) => {
                let t: String = s.plain().chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect();
                let mut t = t.trim().to_lowercase();
                while t.contains("##") {
                    t = t.replace("##", "#");
                }
                Some(format!("{pos}{t}"))
            }
            Item::Img(u) => Some(format!("{pos}img:{u}")),
        }
    };
    let mut n: HashMap<String, usize> = HashMap::new();
    for (_, h, bx, ..) in all.iter() {
        let mut s: Vec<String> = bx.iter().filter_map(|b| sig(b, *h)).collect();
        s.sort();
        s.dedup();
        for k in s {
            *n.entry(k).or_default() += 1;
        }
    }
    // ganjil/genap bisa berbeda: cukup ~40% halaman
    let need = 3.max((all.len() as f64 * 0.4).ceil() as usize);
    for (_, h, bx, ..) in all.iter_mut() {
        bx.retain(|b| sig(b, *h).map(|s| n[&s] < need).unwrap_or(true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages() {
        assert_eq!(parse_pages("1-3, 7").unwrap(), [1, 2, 3, 7]);
        assert!(parse_pages("3-1").is_err());
        assert!(parse_pages("x").is_err());
        assert!(parse_pages("").unwrap().is_empty());
    }
    #[test]
    fn hyphen() {
        let r = |t: &str| vec![Run { text: t.into(), bold: false, italic: false, mono: false, link: None }];
        let j = |a: &str, b: &str| {
            let mut x = r(a);
            join_lines(&mut x, &r(b));
            x.iter().map(|r| r.text.as_str()).collect::<String>()
        };
        assert_eq!(j("pemerin-", "tahan daerah"), "pemerintahan daerah");
        assert_eq!(j("para anak-", "anak sekolah"), "para anak-anak sekolah");
        assert_eq!(j("satu", "dua"), "satu dua");
    }
    #[test]
    fn escapes() {
        assert_eq!(esc("# a_b *c*", true), "\\# a_b \\*c\\*");
    }
}
