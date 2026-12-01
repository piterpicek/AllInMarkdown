//! Interpreter aliran konten: mengumpulkan glif berposisi dan penempatan gambar.
use super::{arr, dict, font::Font, num, res, stream};
use lopdf::{content::Content, Dictionary, Document, Object, ObjectId, Stream};
use std::{collections::HashMap, rc::Rc};

pub type M = [f64; 6];
pub fn mul(a: &M, b: &M) -> M {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}
fn pt(m: &M, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// Koordinat halaman tegak, y ke bawah dari tepi atas.
#[derive(Clone, Debug)]
pub struct Ch {
    pub x: f64,
    pub x1: f64,
    /// garis dasar
    pub y: f64,
    pub size: f64,
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    pub rotated: bool,
    pub link: Option<usize>,
}

pub struct Img<'a> {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub id: Option<ObjectId>,
    pub stream: std::borrow::Cow<'a, Stream>,
    pub rs: Option<&'a Dictionary>,
}

#[derive(Default)]
pub struct Page<'a> {
    pub w: f64,
    pub h: f64,
    pub chars: Vec<Ch>,
    pub imgs: Vec<Img<'a>>,
    pub links: Vec<String>,
    pub unknown: usize,
    /// bentuk kecil terisi (calon tanda butir): x0,y0,x1,y1
    pub marks: Vec<[f64; 4]>,
}

#[derive(Clone)]
struct Gs {
    ctm: M,
    font: Option<Rc<Font>>,
    size: f64,
    cs: f64,
    ws: f64,
    hs: f64,
    lead: f64,
    rise: f64,
}

pub struct Interp<'a> {
    doc: &'a Document,
    fonts: HashMap<ObjectId, Rc<Font>>,
    page: Page<'a>,
    ops: usize,
}

const ID: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

impl<'a> Interp<'a> {
    pub fn new(doc: &'a Document) -> Self {
        Interp { doc, fonts: HashMap::new(), page: Page::default(), ops: 0 }
    }

    pub fn page(&mut self, id: ObjectId) -> Option<Page<'a>> {
        let doc = self.doc;
        let d = doc.get_dictionary(id).ok()?;
        let inherit = |k: &[u8]| -> Option<&'a Object> {
            let mut cur = d;
            for _ in 0..32 {
                if let Ok(o) = cur.get(k) {
                    return Some(res(doc, o));
                }
                cur = dict(doc, cur, b"Parent")?;
            }
            None
        };
        let bx = inherit(b"CropBox").or_else(|| inherit(b"MediaBox")).and_then(|o| o.as_array().ok());
        let bx: Vec<f64> = bx.map(|a| a.iter().filter_map(|x| num(res(doc, x))).collect()).unwrap_or_default();
        let (x0, y0, x1, y1) = if bx.len() == 4 { (bx[0].min(bx[2]), bx[1].min(bx[3]), bx[0].max(bx[2]), bx[1].max(bx[3])) } else { (0.0, 0.0, 612.0, 792.0) };
        let (w, h) = (x1 - x0, y1 - y0);
        let rot = inherit(b"Rotate").and_then(num).unwrap_or(0.0) as i64;
        let (base, pw, ph): (M, f64, f64) = match rot.rem_euclid(360) {
            90 => ([0.0, 1.0, 1.0, 0.0, -y0, -x0], h, w),
            180 => ([-1.0, 0.0, 0.0, 1.0, x1, -y0], w, h),
            270 => ([0.0, -1.0, -1.0, 0.0, y1, x1], h, w),
            _ => ([1.0, 0.0, 0.0, -1.0, -x0, y1], w, h),
        };
        self.page = Page { w: pw, h: ph, ..Default::default() };
        self.ops = 0;
        let rs = inherit(b"Resources").and_then(|o| o.as_dict().ok());
        let data = doc.get_page_content_with_limit(id, 256 << 20).ok()?;
        let gs = Gs { ctm: base, font: None, size: 0.0, cs: 0.0, ws: 0.0, hs: 1.0, lead: 0.0, rise: 0.0 };
        self.run(&data, rs, gs, 0);
        self.annots(d, &base);
        Some(std::mem::take(&mut self.page))
    }

    fn annots(&mut self, d: &'a Dictionary, base: &M) {
        let doc = self.doc;
        for a in arr(doc, d, b"Annots").map(|v| v.as_slice()).unwrap_or(&[]) {
            let Ok(a) = res(doc, a).as_dict() else { continue };
            let Some(act) = dict(doc, a, b"A") else { continue };
            let Some(Ok(uri)) = act.get(b"URI").ok().map(|u| res(doc, u).as_str()) else { continue };
            let r: Vec<f64> = arr(doc, a, b"Rect").map(|v| v.iter().filter_map(|x| num(res(doc, x))).collect()).unwrap_or_default();
            if r.len() != 4 {
                continue;
            }
            let (p, q) = (pt(base, r[0], r[1]), pt(base, r[2], r[3]));
            let (lx, rx, ty, by) = (p.0.min(q.0), p.0.max(q.0), p.1.min(q.1), p.1.max(q.1));
            let ix = self.page.links.len();
            self.page.links.push(String::from_utf8_lossy(uri).into_owned());
            for c in &mut self.page.chars {
                let (cx, cy) = ((c.x + c.x1) / 2.0, c.y - c.size * 0.3);
                if cx > lx && cx < rx && cy > ty && cy < by {
                    c.link = Some(ix);
                }
            }
        }
    }

    fn font(&mut self, rs: Option<&'a Dictionary>, n: &[u8]) -> Option<Rc<Font>> {
        let doc = self.doc;
        let fd = dict(doc, rs?, b"Font")?;
        let o = fd.get(n).ok()?;
        if let Object::Reference(id) = o {
            if let Some(f) = self.fonts.get(id) {
                return Some(f.clone());
            }
            let f = Rc::new(Font::load(doc, res(doc, o).as_dict().ok()?));
            self.fonts.insert(*id, f.clone());
            return Some(f);
        }
        Some(Rc::new(Font::load(doc, o.as_dict().ok()?)))
    }

    fn run(&mut self, data: &[u8], rs: Option<&'a Dictionary>, mut gs: Gs, depth: usize) {
        if depth > 12 {
            return;
        }
        let doc = self.doc;
        let Ok(content) = Content::decode(data) else { return };
        let mut stack: Vec<Gs> = Vec::new();
        let (mut tm, mut tlm) = (ID, ID);
        let mut path: Option<[f64; 4]> = None;
        for op in content.operations {
            self.ops += 1;
            if self.ops > 8_000_000 {
                return;
            }
            let a = &op.operands;
            let n = |i: usize| a.get(i).and_then(num).unwrap_or(0.0);
            match op.operator.as_str() {
                "q" => stack.push(gs.clone()),
                "Q" => {
                    if let Some(g) = stack.pop() {
                        gs = g;
                    }
                }
                "cm" => gs.ctm = mul(&[n(0), n(1), n(2), n(3), n(4), n(5)], &gs.ctm),
                "BT" => {
                    tm = ID;
                    tlm = ID;
                }
                "Tf" => {
                    if let Some(Object::Name(f)) = a.first() {
                        gs.font = self.font(rs, f);
                    }
                    gs.size = n(1);
                }
                "Tc" => gs.cs = n(0),
                "Tw" => gs.ws = n(0),
                "Tz" => gs.hs = n(0) / 100.0,
                "TL" => gs.lead = n(0),
                "Ts" => gs.rise = n(0),
                "Td" | "TD" => {
                    if op.operator == "TD" {
                        gs.lead = -n(1);
                    }
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, n(0), n(1)], &tlm);
                    tm = tlm;
                }
                "Tm" => {
                    tlm = [n(0), n(1), n(2), n(3), n(4), n(5)];
                    tm = tlm;
                }
                "T*" | "'" | "\"" => {
                    if op.operator == "\"" {
                        gs.ws = n(0);
                        gs.cs = n(1);
                    }
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -gs.lead], &tlm);
                    tm = tlm;
                    if let Some(Object::String(s, _)) = a.last() {
                        self.show(&gs, &mut tm, s);
                    }
                }
                "Tj" => {
                    if let Some(Object::String(s, _)) = a.first() {
                        self.show(&gs, &mut tm, s);
                    }
                }
                "TJ" => {
                    if let Some(Object::Array(v)) = a.first() {
                        for x in v {
                            match x {
                                Object::String(s, _) => self.show(&gs, &mut tm, s),
                                o => {
                                    if let Some(k) = num(o) {
                                        let tx = -k / 1000.0 * gs.size * gs.hs;
                                        tm = mul(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], &tm);
                                    }
                                }
                            }
                        }
                    }
                }
                o @ ("m" | "l" | "c" | "v" | "y" | "re") => {
                    let mut add = |x: f64, y: f64| {
                        let (x, y) = pt(&gs.ctm, x, y);
                        let b = path.get_or_insert([x, y, x, y]);
                        *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                    };
                    if o == "re" {
                        add(n(0), n(1));
                        add(n(0) + n(2), n(1) + n(3));
                    } else {
                        for k in 0..a.len() / 2 {
                            add(n(2 * k), n(2 * k + 1));
                        }
                    }
                }
                "n" => path = None,
                "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "S" | "s" => {
                    if let Some(b) = path.take() {
                        let (w, h) = (b[2] - b[0], b[3] - b[1]);
                        if w > 1.2 && w < 9.0 && (w - h).abs() < 0.25 * w {
                            self.page.marks.push(b);
                        }
                    }
                }
                "gs" => {
                    let g = a.first().and_then(|o| o.as_name().ok()).and_then(|k| dict(doc, rs?, b"ExtGState")?.get(k).ok()).and_then(|o| res(doc, o).as_dict().ok());
                    if let Some(f) = g.and_then(|g| arr(doc, g, b"Font")) {
                        if let (Some(fo), Some(sz)) = (f.first(), f.get(1).and_then(num)) {
                            if let Ok(d) = res(doc, fo).as_dict() {
                                gs.font = Some(Rc::new(Font::load(doc, d)));
                                gs.size = sz;
                            }
                        }
                    }
                }
                "Do" => {
                    let Some(nm) = a.first().and_then(|o| o.as_name().ok()) else { continue };
                    let Some(o) = rs.and_then(|r| dict(doc, r, b"XObject")).and_then(|d| d.get(nm).ok()) else { continue };
                    let Some(s) = stream(doc, o) else { continue };
                    match super::name(doc, &s.dict, b"Subtype").as_deref() {
                        Some("Image") => {
                            let id = o.as_reference().ok();
                            self.image(&gs.ctm, std::borrow::Cow::Borrowed(s), id, rs);
                        }
                        Some("Form") => {
                            let Ok(c) = s.get_plain_content_with_limit(256 << 20) else { continue };
                            let mut g = gs.clone();
                            if let Some(m) = arr(doc, &s.dict, b"Matrix") {
                                let v: Vec<f64> = m.iter().filter_map(|x| num(res(doc, x))).collect();
                                if v.len() == 6 {
                                    g.ctm = mul(&[v[0], v[1], v[2], v[3], v[4], v[5]], &g.ctm);
                                }
                            }
                            let r = dict(doc, &s.dict, b"Resources").or(rs);
                            self.run(&c, r, g, depth + 1);
                        }
                        _ => {}
                    }
                }
                "BI" => {
                    if let Some(Object::Stream(s)) = a.first() {
                        self.image(&gs.ctm, std::borrow::Cow::Owned(s.clone()), None, rs);
                    }
                }
                _ => {}
            }
        }
    }

    fn image(&mut self, m: &M, s: std::borrow::Cow<'a, Stream>, id: Option<ObjectId>, rs: Option<&'a Dictionary>) {
        let p = [pt(m, 0.0, 0.0), pt(m, 1.0, 0.0), pt(m, 0.0, 1.0), pt(m, 1.0, 1.0)];
        let f = |g: fn(f64, f64) -> f64, k: usize| p.iter().map(|q| if k == 0 { q.0 } else { q.1 }).reduce(g).unwrap();
        let (x0, x1, y0, y1) = (f(f64::min, 0), f(f64::max, 0), f(f64::min, 1), f(f64::max, 1));
        self.page.imgs.push(Img { x0, y0, x1, y1, id, stream: s, rs });
    }

    fn show(&mut self, gs: &Gs, tm: &mut M, s: &[u8]) {
        let Some(f) = gs.font.clone() else { return };
        for g in f.decode(s) {
            let trm = mul(&mul(&[gs.size * gs.hs, 0.0, 0.0, gs.size, 0.0, gs.rise], tm), &gs.ctm);
            let (x, y) = (trm[4], trm[5]);
            let size = (trm[2] * trm[2] + trm[3] * trm[3]).sqrt();
            let (x1, y1) = pt(&trm, g.w, 0.0);
            let rotated = (y1 - y).abs() > 0.2 * (x1 - x).abs() + 0.05 * size || x1 < x - 0.01;
            if !g.known {
                self.page.unknown += 1;
            }
            if !g.text.is_empty() && size > 0.5 && x.is_finite() && y.is_finite() && x > -50.0 && x < self.page.w + 50.0 && y > -50.0 && y < self.page.h + 50.0 {
                self.page.chars.push(Ch { x, x1: x1.max(x), y, size, text: g.text, bold: f.bold, italic: f.italic, mono: f.mono, rotated, link: None });
            }
            let tx = (g.w * gs.size + gs.cs + if g.space { gs.ws } else { 0.0 }) * gs.hs;
            *tm = mul(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], tm);
        }
    }
}
