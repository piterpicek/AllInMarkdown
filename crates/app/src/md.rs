//! Pohon dokumen GFM untuk pratinjau.
use aim_core::repo::heading_slug;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::{collections::HashMap, ops::Range};

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const STRIKE: u8 = 4;
pub const CODE: u8 = 8;
pub const UNDER: u8 = 16;
pub const SUB: u8 = 32;
pub const SUP: u8 = 64;
pub const KBD: u8 = 128;

#[derive(Clone, Debug, PartialEq)]
pub enum Inl {
    Text { s: String, st: u8, link: Option<usize> },
    Img { url: String, alt: String, w: Option<f32>, h: Option<f32>, link: Option<usize>, raw: String },
    Br,
    /// potongan yang disimpan apa adanya di sumber (emoji :kode:, rumus, catatan kaki, HTML)
    Atom { show: String, raw: String, st: u8, link: Option<usize> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Al {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alert {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub src: Range<usize>,
    /// (tercentang, offset byte '[')
    pub task: Option<(bool, usize)>,
    pub blocks: Vec<Block>,
}

impl Item {
    /// Butir tanpa teks sendiri: posisi sisip setelah penandanya.
    pub fn bare(&self, text: &str) -> Option<usize> {
        let own = match self.blocks.first() {
            None => true,
            Some(b) => matches!(b.kind, Kind::List { .. }) && text.get(self.src.start..b.src.start).map(|s| s.contains('\n')).unwrap_or(false),
        };
        if !own || self.src.end <= self.src.start {
            return None;
        }
        let line = text.get(self.src.start..)?.lines().next().unwrap_or("");
        Some(self.src.start + crate::ops::marker(line).max(1).min(line.len()))
    }
}

#[derive(Clone, Debug)]
pub enum Kind {
    Heading(u8, Vec<Inl>, String),
    Para(Vec<Inl>, Al),
    Code(String, String),
    Quote(Option<Alert>, Vec<Block>),
    List { start: Option<u64>, tight: bool, items: Vec<Item> },
    Table { al: Vec<Al>, head: Vec<Vec<Inl>>, rows: Vec<Vec<Vec<Inl>>>, at: Vec<Vec<Range<usize>>> },
    Rule,
    Details(Vec<Inl>, Vec<Block>, bool),
    Foot(String, Vec<Block>),
    Meta(Vec<(String, String)>),
    Math(String),
}

#[derive(Clone, Debug)]
pub struct Block {
    pub kind: Kind,
    pub src: Range<usize>,
    /// rentang sumber isi sebaris yang boleh disunting langsung
    pub inner: Option<Range<usize>>,
}

#[derive(Default, Debug)]
pub struct Tree {
    pub blocks: Vec<Block>,
    pub links: Vec<String>,
    /// (judul, tautan otomatis) sejajar dengan links
    pub meta: Vec<(String, bool)>,
}

enum Frame {
    Root(Vec<Block>),
    Quote(Option<Alert>, Vec<Block>, usize),
    List { start: Option<u64>, items: Vec<Item>, at: usize, tight: bool },
    Item { task: Option<(bool, usize)>, blocks: Vec<Block>, at: usize },
    Details { sum: Vec<Inl>, blocks: Vec<Block>, at: usize, open: bool },
    Foot(String, Vec<Block>, usize),
}

struct B<'a> {
    text: &'a str,
    stack: Vec<Frame>,
    links: Vec<String>,
    meta: Vec<(String, bool)>,
    /// rentang sumber isi sebaris yang sedang dikumpulkan
    ir: Option<Range<usize>>,
    complex: bool,
    inl: Vec<Inl>,
    st: Vec<u8>,
    html_st: Vec<(String, u8)>,
    link: Vec<Option<usize>>,
    in_inline: bool,
    implicit: Option<usize>,
    html_align: Vec<Al>,
}

impl B<'_> {
    fn blocks(&mut self) -> &mut Vec<Block> {
        match self.stack.last_mut().unwrap() {
            Frame::Root(b) | Frame::Quote(_, b, _) | Frame::Item { blocks: b, .. } | Frame::Details { blocks: b, .. } | Frame::Foot(_, b, _) => b,
            Frame::List { items, .. } => {
                if items.is_empty() {
                    items.push(Item { src: 0..0, task: None, blocks: vec![] });
                }
                &mut items.last_mut().unwrap().blocks
            }
        }
    }
    fn push(&mut self, kind: Kind, src: Range<usize>) {
        self.blocks().push(Block { kind, src, inner: None });
    }
    fn push_in(&mut self, kind: Kind, src: Range<usize>, inner: Option<Range<usize>>) {
        self.blocks().push(Block { kind, src, inner });
    }
    fn style(&self) -> u8 {
        self.st.iter().fold(0, |a, b| a | b) | self.html_st.iter().fold(0, |a, b| a | b.1)
    }
    fn cur_link(&self) -> Option<usize> {
        self.link.iter().rev().flatten().next().copied()
    }
    fn text(&mut self, s: &str, extra: u8) {
        if s.is_empty() {
            return;
        }
        let st = self.style() | extra;
        let link = self.cur_link();
        if let Some(Inl::Text { s: l, st: a, link: k }) = self.inl.last_mut() {
            if *a == st && *k == link {
                l.push_str(s);
                return;
            }
        }
        self.inl.push(Inl::Text { s: s.into(), st, link });
    }
    fn add_link(&mut self, u: &str) -> usize {
        self.add_link_meta(u, "", false)
    }
    fn add_link_meta(&mut self, u: &str, title: &str, auto: bool) -> usize {
        self.links.push(u.to_string());
        self.meta.push((title.to_string(), auto));
        self.links.len() - 1
    }
    /// Butir rapat: teks langsung tanpa paragraf.
    fn flush_implicit(&mut self, end: usize) {
        if let Some(at) = self.implicit.take() {
            let v = std::mem::take(&mut self.inl);
            if v.iter().any(|i| !matches!(i, Inl::Text { s, .. } if s.trim().is_empty())) {
                let inner = self.take_inner();
                self.push_in(Kind::Para(trim(v), Al::Left), at..end, inner);
            }
        }
    }
    fn atom(&mut self, show: &str, raw: &str, extra: u8) {
        let st = self.style() | extra;
        let link = self.cur_link();
        self.inl.push(Inl::Atom { show: show.into(), raw: raw.into(), st, link });
    }
    /// Rentang isi, atau None bila isinya terlalu rumit untuk ditulis ulang.
    fn take_inner(&mut self) -> Option<Range<usize>> {
        let mut r = self.ir.take();
        // rentang teks ter-escape dimulai setelah garis miringnya
        if let Some(x) = &mut r {
            let n = self.text[..x.start].bytes().rev().take_while(|b| *b == b'\\').count();
            if n % 2 == 1 {
                x.start -= 1;
            }
        }
        if std::mem::take(&mut self.complex) { None } else { r }
    }
    /// Teks dengan emoji :kode: menjadi atom.
    fn emoji_text(&mut self, t: &str) {
        let mut rest = t;
        while let Some((i, e, s)) = find_emoji(rest) {
            let (a, code) = (rest[..i].to_string(), rest[i..e].to_string());
            self.text(&a, 0);
            self.atom(s, &code, 0);
            rest = &rest[e..];
        }
        let r = rest.to_string();
        self.text(&r, 0);
    }
    fn plain(&mut self, t: &str) {
        // emoji :kode: dan tautan polos
        if self.cur_link().is_some() || self.style() & CODE != 0 {
            if self.style() & CODE != 0 {
                self.text(t, 0);
            } else {
                self.emoji_text(t);
            }
            return;
        }
        let mut rest = t;
        while let Some(i) = find_url(rest) {
            let e = i + url_len(&rest[i..]);
            let (a, u) = (&rest[..i], &rest[i..e]);
            let a = a.to_string();
            let u = u.to_string();
            self.emoji_text(&a);
            let full = if u.starts_with("www.") { format!("https://{u}") } else { u.clone() };
            let l = self.add_link_meta(&full, "", true);
            self.link.push(Some(l));
            self.text(&u, 0);
            self.link.pop();
            rest = &rest[e..];
        }
        let r = rest.to_string();
        self.emoji_text(&r);
    }

    fn html_tag(&mut self, tag: &str) {
        let inner = tag.trim_start_matches('<').trim_end_matches('>').trim_end_matches('/').trim();
        if inner.starts_with("!--") {
            self.complex = true;
            return;
        }
        let close = inner.starts_with('/');
        let body = inner.trim_start_matches('/');
        let name: String = body.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        // tag beratribut atau tak dikenal tidak boleh ditulis ulang
        let simple = ["b", "strong", "i", "em", "s", "del", "code", "kbd", "u", "ins", "sub", "sup", "br"];
        if !(simple.contains(&name.as_str()) && body.trim_end_matches('/').trim().len() == name.len()) {
            self.complex = true;
        }
        let st = match name.as_str() {
            "b" | "strong" | "summary" => BOLD,
            "i" | "em" | "cite" | "var" => ITALIC,
            "s" | "del" | "strike" => STRIKE,
            "code" | "samp" | "tt" | "pre" => CODE,
            "kbd" => KBD,
            "u" | "ins" => UNDER,
            "sub" => SUB,
            "sup" => SUP,
            _ => 0,
        };
        if st != 0 {
            if close {
                if let Some(i) = self.html_st.iter().rposition(|x| x.0 == name) {
                    self.html_st.remove(i);
                }
            } else {
                self.html_st.push((name, st));
            }
            return;
        }
        match name.as_str() {
            "br" => self.inl.push(Inl::Br),
            "a" => {
                if close {
                    self.link.pop();
                } else {
                    let l = attr(body, "href").map(|h| self.add_link(&h));
                    self.link.push(l);
                }
            }
            "img" => {
                if let Some(u) = attr(body, "src") {
                    let dim = |k| attr(body, k).and_then(|v| v.trim_end_matches("px").parse::<f32>().ok());
                    let link = self.cur_link();
                    self.inl.push(Inl::Img { url: u, alt: attr(body, "alt").unwrap_or_default(), w: dim("width"), h: dim("height"), link, raw: tag.to_string() });
                }
            }
            _ => {}
        }
    }

    fn html_block(&mut self, h: &str, src: Range<usize>) {
        let mut heading: Option<u8> = None;
        let mut li = false;
        let mut i = 0;
        let flush = |b: &mut Self, heading: &mut Option<u8>, li: &mut bool| {
            let v = trim(std::mem::take(&mut b.inl));
            if v.is_empty() {
                return;
            }
            let al = b.html_align.last().copied().unwrap_or(Al::Left);
            match heading.take() {
                Some(n) => {
                    let t = plain_text(&v);
                    let slug = heading_slug(&t);
                    if al == Al::Left {
                        b.push(Kind::Heading(n, v, slug), src.clone());
                    } else {
                        // judul rata tengah: paragraf tebal
                        let v = v.into_iter().map(|x| if let Inl::Text { s, st, link } = x { Inl::Text { s, st: st | BOLD, link } } else { x }).collect();
                        b.push(Kind::Para(v, al), src.clone());
                    }
                }
                None if *li => {
                    *li = false;
                    let blk = Block { kind: Kind::Para(v, Al::Left), src: src.clone(), inner: None };
                    b.push(Kind::List { start: None, tight: true, items: vec![Item { src: src.clone(), task: None, blocks: vec![blk] }] }, src.clone());
                }
                None => b.push(Kind::Para(v, al), src.clone()),
            }
        };
        while i < h.len() {
            if h[i..].starts_with("<!--") {
                i += h[i..].find("-->").map(|k| k + 3).unwrap_or(h.len() - i);
                continue;
            }
            let is_tag = h[i..].starts_with('<') && h[i + 1..].chars().next().map(|c| c.is_ascii_alphabetic() || c == '/' || c == '!').unwrap_or(false);
            if is_tag {
                let e = i + h[i..].find('>').map(|k| k + 1).unwrap_or(h.len() - i);
                let tag = &h[i..e];
                i = e;
                let inner = tag.trim_matches(|c| c == '<' || c == '>').trim_end_matches('/').trim();
                let close = inner.starts_with('/');
                let body = inner.trim_start_matches('/');
                let name: String = body.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
                match name.as_str() {
                    "p" | "div" | "center" | "section" | "table" | "tr" | "ul" | "ol" | "blockquote" | "picture" | "figure" | "thead" | "tbody" => {
                        if name == "picture" {
                            continue;
                        }
                        flush(self, &mut heading, &mut li);
                        if matches!(name.as_str(), "p" | "div" | "center") {
                            if close {
                                self.html_align.pop();
                            } else {
                                let a = match attr(body, "align").as_deref() {
                                    Some("center") => Al::Center,
                                    Some("right") => Al::Right,
                                    _ if name == "center" => Al::Center,
                                    _ => self.html_align.last().copied().unwrap_or(Al::Left),
                                };
                                self.html_align.push(a);
                            }
                        }
                    }
                    "td" | "th" => {
                        if !close && !self.inl.is_empty() {
                            self.text("   ", 0);
                        }
                    }
                    "li" => {
                        flush(self, &mut heading, &mut li);
                        li = !close;
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        if close {
                            heading = Some(name.as_bytes()[1] - b'0');
                            flush(self, &mut heading, &mut li);
                            heading = None;
                            if attr(body, "align").is_none() {
                                self.html_align.pop();
                            }
                        } else {
                            flush(self, &mut heading, &mut li);
                            let a = if attr(body, "align").as_deref() == Some("center") { Al::Center } else { self.html_align.last().copied().unwrap_or(Al::Left) };
                            self.html_align.push(a);
                        }
                    }
                    "hr" => {
                        flush(self, &mut heading, &mut li);
                        self.push(Kind::Rule, src.clone());
                    }
                    "details" => {
                        flush(self, &mut heading, &mut li);
                        if close {
                            self.close_details(src.end);
                        } else {
                            self.stack.push(Frame::Details { sum: vec![], blocks: vec![], at: src.start, open: body.contains(" open") });
                        }
                    }
                    "summary" => {
                        if close {
                            let v = trim(std::mem::take(&mut self.inl));
                            if let Some(Frame::Details { sum, .. }) = self.stack.last_mut() {
                                *sum = v;
                            }
                        } else {
                            flush(self, &mut heading, &mut li);
                        }
                    }
                    "source" | "script" | "style" => {}
                    _ => self.html_tag(tag),
                }
            } else {
                let step = h[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                let k = h[i + step..].find('<').map(|k| i + step + k).unwrap_or(h.len());
                let t = entities(&h[i..k]);
                let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
                let lead = h[i..k].starts_with(char::is_whitespace) && !self.inl.is_empty();
                let trail = h[i..k].ends_with(char::is_whitespace);
                if t.is_empty() {
                    if lead {
                        self.text(" ", 0);
                    }
                } else {
                    let t = format!("{}{t}{}", if lead { " " } else { "" }, if trail { " " } else { "" });
                    self.plain(&t);
                }
                i = k;
            }
        }
        flush(self, &mut heading, &mut li);
    }

    fn close_details(&mut self, end: usize) {
        if let Some(i) = self.stack.iter().rposition(|f| matches!(f, Frame::Details { .. })) {
            if i == self.stack.len() - 1 {
                if let Some(Frame::Details { sum, blocks, at, open }) = self.stack.pop() {
                    self.push(Kind::Details(sum, blocks, open), at..end);
                }
            }
        }
    }
}

pub fn plain_text(v: &[Inl]) -> String {
    v.iter()
        .map(|x| match x {
            Inl::Text { s, .. } => s.as_str(),
            Inl::Atom { show, .. } => show.as_str(),
            _ => "",
        })
        .collect()
}

fn trim(mut v: Vec<Inl>) -> Vec<Inl> {
    while matches!(v.first(), Some(Inl::Br)) || matches!(v.first(), Some(Inl::Text { s, .. }) if s.trim().is_empty()) {
        v.remove(0);
    }
    while matches!(v.last(), Some(Inl::Br)) || matches!(v.last(), Some(Inl::Text { s, .. }) if s.trim().is_empty()) {
        v.pop();
    }
    v
}

fn attr(tag: &str, key: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find(key) {
        let at = from + i;
        from = at + key.len();
        if at > 0 && !low.as_bytes()[at - 1].is_ascii_whitespace() {
            continue;
        }
        let r = tag[from..].trim_start();
        if let Some(r) = r.strip_prefix('=') {
            let r = r.trim_start();
            let q = r.chars().next()?;
            return Some(if q == '"' || q == '\'' { entities(r[1..].split(q).next()?) } else { r.split(|c: char| c.is_whitespace() || c == '>').next()?.to_string() });
        }
    }
    None
}

fn entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&nbsp;", "\u{a0}").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&copy;", "©").replace("&mdash;", "—").replace("&ndash;", "–").replace("&bull;", "•").replace("&amp;", "&")
}

fn find_url(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    ["https://", "http://", "www."]
        .iter()
        .filter_map(|p| {
            let mut from = 0;
            while let Some(k) = s[from..].find(p) {
                let i = from + k;
                let ok = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'/');
                if ok && s[i + p.len()..].chars().next().map(|c| c.is_alphanumeric()).unwrap_or(false) {
                    return Some(i);
                }
                from = i + p.len();
            }
            None
        })
        .min()
}
fn url_len(s: &str) -> usize {
    let mut e = s.find(|c: char| c.is_whitespace() || c == '<').unwrap_or(s.len());
    loop {
        let t = &s[..e];
        match t.chars().last() {
            Some('.' | ',' | ':' | ';' | '!' | '?' | '"' | '\'' | '*' | '_' | '~') => e -= 1,
            Some(')') if t.matches(')').count() > t.matches('(').count() => e -= 1,
            _ => return e,
        }
    }
}

const EMOJI: &str = "smile=😄 smiley=😃 grin=😁 laughing=😆 joy=😂 wink=😉 heart=❤ thumbsup=👍 +1=👍 thumbsdown=👎 -1=👎 ok_hand=👌 clap=👏 tada=🎉 rocket=🚀 fire=🔥 star=⭐ sparkles=✨ zap=⚡ bug=🐛 memo=📝 pencil=📝 book=📖 books=📚 warning=⚠ x=❌ white_check_mark=✅ heavy_check_mark=✔ construction=🚧 bulb=💡 lock=🔒 key=🔑 gear=⚙ wrench=🔧 hammer=🔨 package=📦 link=🔗 mag=🔍 eyes=👀 question=❓ exclamation=❗ information_source=ℹ arrow_right=➡ arrow_left=⬅ arrow_up=⬆ arrow_down=⬇ point_right=👉 calendar=📆 clock=🕐 email=📧 phone=☎ house=🏠 computer=💻 iphone=📱 file_folder=📁 open_file_folder=📂 page_facing_up=📄 clipboard=📋 chart_with_upwards_trend=📈 bar_chart=📊 100=💯 pray=🙏 muscle=💪 wave=👋 coffee=☕ recycle=♻ globe_with_meridians=🌐 art=🎨 speech_balloon=💬 pushpin=📌 paperclip=📎 trophy=🏆";

/// (awal, akhir, emoji) kode :nama: pertama.
fn find_emoji(t: &str) -> Option<(usize, usize, &'static str)> {
    if t.matches(':').count() < 2 {
        return None;
    }
    use std::sync::OnceLock;
    static M: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let m = M.get_or_init(|| EMOJI.split(' ').filter_map(|p| p.split_once('=')).collect());
    let mut from = 0;
    while let Some(i) = t[from..].find(':').map(|k| k + from) {
        let k = t[i + 1..].find(':')?;
        if let Some(e) = m.get(&t[i + 1..i + 1 + k]) {
            return Some((i, i + k + 2, e));
        }
        from = i + 1;
    }
    None
}

/// LaTeX sederhana -> Unicode (pendekatan tanpa mesin matematika).
pub fn math(s: &str) -> String {
    const T: &str = "alpha=α beta=β gamma=γ delta=δ epsilon=ε varepsilon=ε zeta=ζ eta=η theta=θ iota=ι kappa=κ lambda=λ mu=μ nu=ν xi=ξ pi=π rho=ρ sigma=σ tau=τ phi=φ varphi=φ chi=χ psi=ψ omega=ω Gamma=Γ Delta=Δ Theta=Θ Lambda=Λ Xi=Ξ Pi=Π Sigma=Σ Phi=Φ Psi=Ψ Omega=Ω times=× cdot=· div=÷ pm=± mp=∓ leq=≤ le=≤ geq=≥ ge=≥ neq=≠ ne=≠ approx=≈ equiv=≡ infty=∞ sum=∑ prod=∏ int=∫ partial=∂ nabla=∇ in=∈ notin=∉ subset=⊂ subseteq=⊆ cup=∪ cap=∩ emptyset=∅ forall=∀ exists=∃ neg=¬ land=∧ lor=∨ to=→ rightarrow=→ leftarrow=← Rightarrow=⇒ Leftarrow=⇐ leftrightarrow=↔ iff=⇔ ldots=… cdots=⋯ sqrt=√ angle=∠ degree=° prime=′ quad=\u{2003} left= right= , = ; = ! = displaystyle= ";
    let get = |n: &str| T.split(' ').filter_map(|p| p.split_once('=')).find(|p| p.0 == n).map(|p| p.1);
    let cs: Vec<char> = s.trim().chars().collect();
    fn group(cs: &[char], i: &mut usize) -> String {
        while *i < cs.len() && cs[*i] == ' ' {
            *i += 1;
        }
        if *i < cs.len() && cs[*i] == '{' {
            let (mut d, st) = (0, *i + 1);
            while *i < cs.len() {
                match cs[*i] {
                    '{' => d += 1,
                    '}' => {
                        d -= 1;
                        if d == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                *i += 1;
            }
            let r = cs[st..(*i).min(cs.len())].iter().collect();
            *i = (*i + 1).min(cs.len());
            return r;
        }
        if *i < cs.len() {
            let st = *i;
            *i += 1;
            if cs[st] == '\\' {
                while *i < cs.len() && cs[*i].is_ascii_alphabetic() {
                    *i += 1;
                }
            }
            return cs[st..*i].iter().collect();
        }
        String::new()
    }
    let script = |t: &str, sup: bool| -> String {
        let (a, b) = if sup { ("0123456789+-=()niabcdefghjklmoprstuvwxyzT", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱᵃᵇᶜᵈᵉᶠᵍʰʲᵏˡᵐᵒᵖʳˢᵗᵘᵛʷˣʸᶻᵀ") } else { ("0123456789+-=()aehijklmnoprstuvx", "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ") };
        let mapped: Option<String> = t.chars().map(|c| a.chars().position(|x| x == c).and_then(|i| b.chars().nth(i))).collect();
        mapped.unwrap_or_else(|| format!("{}({t})", if sup { "^" } else { "_" }))
    };
    let mut o = String::new();
    let mut i = 0;
    while i < cs.len() {
        match cs[i] {
            '\\' => {
                let st = i + 1;
                i += 1;
                while i < cs.len() && cs[i].is_ascii_alphabetic() {
                    i += 1;
                }
                if i == st && i < cs.len() {
                    i += 1;
                }
                let n: String = cs[st..i].iter().collect();
                match n.as_str() {
                    "frac" | "dfrac" | "tfrac" => {
                        let (a, b) = (math(&group(&cs, &mut i)), math(&group(&cs, &mut i)));
                        let w = |x: &str| if x.chars().count() > 1 { format!("({x})") } else { x.to_string() };
                        o += &format!("{}/{}", w(&a), w(&b));
                    }
                    "sqrt" => {
                        let a = math(&group(&cs, &mut i));
                        o += &if a.chars().count() > 1 { format!("√({a})") } else { format!("√{a}") };
                    }
                    "text" | "mathrm" | "mathbf" | "mathit" | "operatorname" => o += &group(&cs, &mut i),
                    "\\" => o.push('\n'),
                    "{" | "}" | "%" | "$" | "_" | "#" | "&" => o += &n,
                    k => match get(k) {
                        Some(v) => o += v,
                        None => o += k,
                    },
                }
            }
            '^' | '_' => {
                let sup = cs[i] == '^';
                i += 1;
                let g = math(&group(&cs, &mut i));
                o += &script(&g, sup);
            }
            '{' | '}' => i += 1,
            '&' => {
                o.push(' ');
                i += 1;
            }
            c => {
                o.push(c);
                i += 1;
            }
        }
    }
    o
}

pub fn parse(text: &str) -> Tree {
    let opt = Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_GFM | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS | Options::ENABLE_MATH;
    let mut b = B { text, stack: vec![Frame::Root(vec![])], links: vec![], meta: vec![], ir: None, complex: false, inl: vec![], st: vec![], html_st: vec![], link: vec![], in_inline: false, implicit: None, html_align: vec![] };
    let mut slugs: HashMap<String, usize> = HashMap::new();
    let mut code: Option<(String, String)> = None;
    let mut meta: Option<String> = None;
    let mut html: Option<String> = None;
    let mut img: Option<(String, usize)> = None;
    let mut tbl: Option<(Vec<Al>, Vec<Vec<Inl>>, Vec<Vec<Vec<Inl>>>, Vec<Vec<Inl>>)> = None;
    let mut tat: Vec<Vec<Range<usize>>> = vec![];
    let foot_n = |m: &mut Vec<String>, k: &str| -> usize {
        match m.iter().position(|x| x == k) {
            Some(i) => i + 1,
            None => {
                m.push(k.into());
                m.len()
            }
        }
    };
    let mut foots: Vec<String> = Vec::new();
    for (ev, r) in Parser::new_ext(text, opt).into_offset_iter() {
        let inline_ev = matches!(ev, Event::Text(_) | Event::Code(_) | Event::InlineHtml(_) | Event::SoftBreak | Event::HardBreak | Event::InlineMath(_) | Event::DisplayMath(_) | Event::FootnoteReference(_) | Event::TaskListMarker(_))
            || matches!(ev, Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. } | Tag::Subscript | Tag::Superscript));
        if inline_ev && code.is_none() && meta.is_none() && html.is_none() && !matches!(ev, Event::TaskListMarker(_)) {
            b.ir = Some(match b.ir.take() {
                Some(k) => k.start.min(r.start)..k.end.max(r.end),
                None => r.clone(),
            });
        }
        if inline_ev && !b.in_inline && code.is_none() && meta.is_none() && html.is_none() && b.implicit.is_none() {
            b.implicit = Some(r.start);
        }
        if matches!(ev, Event::Start(Tag::Paragraph | Tag::Heading { .. } | Tag::BlockQuote(_) | Tag::CodeBlock(_) | Tag::List(_) | Tag::Table(_) | Tag::HtmlBlock | Tag::FootnoteDefinition(_)) | Event::Rule | Event::End(TagEnd::Item)) {
            b.flush_implicit(r.start.max(b.implicit.unwrap_or(0)));
        }
        match ev {
            Event::Start(t) => match t {
                Tag::Paragraph | Tag::Heading { .. } => {
                    b.in_inline = true;
                    b.ir = None;
                    b.complex = false;
                    b.inl.clear();
                }
                Tag::BlockQuote(k) => {
                    use pulldown_cmark::BlockQuoteKind as Q;
                    let a = k.map(|k| match k {
                        Q::Note => Alert::Note,
                        Q::Tip => Alert::Tip,
                        Q::Important => Alert::Important,
                        Q::Warning => Alert::Warning,
                        Q::Caution => Alert::Caution,
                    });
                    b.stack.push(Frame::Quote(a, vec![], r.start));
                }
                Tag::CodeBlock(k) => {
                    let l = match k {
                        CodeBlockKind::Fenced(l) => l.split([' ', ',', '{']).next().unwrap_or("").to_string(),
                        _ => String::new(),
                    };
                    code = Some((l, String::new()));
                }
                Tag::HtmlBlock => html = Some(String::new()),
                Tag::List(s) => b.stack.push(Frame::List { start: s, items: vec![], at: r.start, tight: true }),
                Tag::Item => {
                    b.ir = None;
                    b.complex = false;
                    b.stack.push(Frame::Item { task: None, blocks: vec![], at: r.start })
                }
                Tag::FootnoteDefinition(l) => {
                    let n = foot_n(&mut foots, &l);
                    b.stack.push(Frame::Foot(n.to_string(), vec![], r.start));
                }
                Tag::Table(a) => {
                    let al = a
                        .iter()
                        .map(|x| match x {
                            Alignment::Center => Al::Center,
                            Alignment::Right => Al::Right,
                            _ => Al::Left,
                        })
                        .collect();
                    tbl = Some((al, vec![], vec![], vec![]));
                    tat.clear();
                    b.in_inline = true;
                }
                Tag::TableHead | Tag::TableRow => {
                    if let Some(t) = &mut tbl {
                        t.3.clear();
                    }
                    tat.push(vec![]);
                }
                Tag::TableCell => {
                    b.ir = None;
                    b.complex = false;
                    b.inl.clear();
                }
                Tag::Emphasis => b.st.push(ITALIC),
                Tag::Strong => b.st.push(BOLD),
                Tag::Strikethrough => b.st.push(STRIKE),
                Tag::Subscript => b.st.push(SUB),
                Tag::Superscript => b.st.push(SUP),
                Tag::Link { dest_url, title, link_type, .. } => {
                    use pulldown_cmark::LinkType as L;
                    let auto = matches!(link_type, L::Autolink);
                    if !matches!(link_type, L::Inline | L::Autolink) {
                        b.complex = true;
                    }
                    let l = b.add_link_meta(&dest_url, &title, auto);
                    b.link.push(Some(l));
                }
                Tag::Image { dest_url, link_type, .. } => {
                    if link_type != pulldown_cmark::LinkType::Inline {
                        b.complex = true;
                    }
                    img = Some((dest_url.to_string(), b.inl.len()));
                    // penanda agar teks alt tidak menyatu dengan teks sebelumnya
                    b.inl.push(Inl::Br);
                }
                Tag::MetadataBlock(_) => meta = Some(String::new()),
                _ => {}
            },
            Event::End(t) => match t {
                TagEnd::Paragraph => {
                    b.in_inline = false;
                    let v = trim(std::mem::take(&mut b.inl));
                    b.html_st.clear();
                    // $$ ... $$ sendirian
                    if let [Inl::Text { s, st, .. }] = v.as_slice() {
                        if *st == 0 && s.starts_with('\u{2}') {
                            let m = s.trim_matches('\u{2}').to_string();
                            b.push(Kind::Math(m), r);
                            continue;
                        }
                    }
                    let v = v
                        .into_iter()
                        .map(|i| match i {
                            Inl::Text { s, st, link } => Inl::Text { s: s.replace('\u{2}', ""), st, link },
                            i => i,
                        })
                        .collect::<Vec<_>>();
                    if let Some(Frame::Item { .. }) = b.stack.last() {
                        // paragraf eksplisit = daftar longgar
                        let k = b.stack.len();
                        if k >= 2 {
                            if let Frame::List { tight, .. } = &mut b.stack[k - 2] {
                                *tight = false;
                            }
                        }
                    }
                    if !v.is_empty() {
                        let al = b.html_align.last().copied().unwrap_or(Al::Left);
                        let inner = b.take_inner();
                        b.push_in(Kind::Para(v, al), r, inner);
                    }
                }
                TagEnd::Heading(l) => {
                    b.in_inline = false;
                    let v = trim(std::mem::take(&mut b.inl));
                    let t = plain_text(&v);
                    let base = heading_slug(&t);
                    let n = slugs.entry(base.clone()).or_insert(0);
                    let slug = if *n == 0 { base } else { format!("{base}-{n}") };
                    *n += 1;
                    // judul kosong: posisi setelah tanda '#'
                    let inner = if b.ir.is_none() {
                        let line = &text[r.start..];
                        let h = line.chars().take_while(|c| *c == '#').count();
                        let at = r.start + h + line[h..].starts_with(' ') as usize;
                        (h > 0).then_some(at..at)
                    } else {
                        b.take_inner()
                    };
                    b.push_in(Kind::Heading(l as u8, v, slug), r, inner);
                }
                TagEnd::BlockQuote(_) => {
                    b.flush_implicit(r.end);
                    if let Some(Frame::Quote(a, v, at)) = b.stack.pop() {
                        b.push(Kind::Quote(a, v), at..r.end);
                    }
                }
                TagEnd::CodeBlock => {
                    if let Some((l, c)) = code.take() {
                        let c = c.strip_suffix('\n').unwrap_or(&c).to_string();
                        if l == "math" {
                            b.push(Kind::Math(c), r);
                        } else {
                            // isi pagar kode di tingkat atas dapat disunting langsung
                            let src = &text[r.clone()];
                            let fence: String = src.chars().take_while(|c| *c == '`' || *c == '~').collect();
                            let inner = if b.stack.len() == 1 && fence.len() >= 3 {
                                src.find('\n').and_then(|a| {
                                    let body = src.trim_end();
                                    let z = body.rfind('\n')? + 1;
                                    (z > a && body[z..].trim_start().starts_with(&fence)).then(|| r.start + a + 1..r.start + z.max(a + 1))
                                })
                            } else {
                                None
                            };
                            b.push_in(Kind::Code(l, c), r, inner);
                        }
                    }
                }
                TagEnd::HtmlBlock => {
                    if let Some(h) = html.take() {
                        b.html_block(&h, r);
                    }
                }
                TagEnd::List(_) => {
                    // details tak tertutup di dalam daftar
                    while matches!(b.stack.last(), Some(Frame::Details { .. })) {
                        b.close_details(r.end);
                    }
                    if let Some(Frame::List { start, items, at, tight }) = b.stack.pop() {
                        b.push(Kind::List { start, tight, items }, at..r.end);
                    }
                }
                TagEnd::Item => {
                    b.flush_implicit(r.end);
                    while matches!(b.stack.last(), Some(Frame::Details { .. })) {
                        b.close_details(r.end);
                    }
                    if let Some(Frame::Item { task, blocks, at }) = b.stack.pop() {
                        if let Some(Frame::List { items, .. }) = b.stack.last_mut() {
                            items.push(Item { src: at..r.end, task, blocks });
                        }
                    }
                }
                TagEnd::FootnoteDefinition => {
                    b.flush_implicit(r.end);
                    if let Some(Frame::Foot(n, v, at)) = b.stack.pop() {
                        b.push(Kind::Foot(n, v), at..r.end);
                    }
                }
                TagEnd::Table => {
                    b.in_inline = false;
                    b.inl.clear();
                    if let Some((al, head, rows, _)) = tbl.take() {
                        let at = std::mem::take(&mut tat);
                        b.push(Kind::Table { al, head, rows, at }, r);
                    }
                }
                TagEnd::TableHead => {
                    if let Some(t) = &mut tbl {
                        t.1 = std::mem::take(&mut t.3);
                    }
                }
                TagEnd::TableRow => {
                    if let Some(t) = &mut tbl {
                        let row = std::mem::take(&mut t.3);
                        t.2.push(row);
                    }
                }
                TagEnd::TableCell => {
                    let v = trim(std::mem::take(&mut b.inl));
                    b.html_st.clear();
                    // sel kosong: titik sisip setelah spasi pertama
                    let cell = if b.ir.is_none() && !b.complex {
                        let lead = text[r.clone()].starts_with('|') as usize;
                        let at = r.start + lead;
                        let at = at + (at < r.end && text[at..].starts_with(' ')) as usize;
                        at..at
                    } else {
                        // rentang terbalik = tidak boleh disunting langsung
                        b.take_inner().unwrap_or(1..0)
                    };
                    if let Some(x) = tat.last_mut() {
                        x.push(cell);
                    }
                    if let Some(t) = &mut tbl {
                        t.3.push(v);
                    }
                }
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Subscript | TagEnd::Superscript => {
                    b.st.pop();
                }
                TagEnd::Link => {
                    b.link.pop();
                }
                TagEnd::Image => {
                    if let Some((url, at)) = img.take() {
                        let alt: String = b.inl.drain(at.min(b.inl.len())..).map(|x| if let Inl::Text { s, .. } = x { s } else { String::new() }).collect();
                        let raw = text[r.clone()].to_string();
                        let link = b.cur_link();
                        b.inl.push(Inl::Img { url, alt, w: None, h: None, link, raw });
                    }
                }
                TagEnd::MetadataBlock(_) => {
                    if let Some(m) = meta.take() {
                        let mut v: Vec<(String, String)> = Vec::new();
                        for l in m.lines() {
                            match l.split_once(':') {
                                Some((k, x)) if !l.starts_with([' ', '-', '\t']) => v.push((k.trim().into(), x.trim().trim_matches('"').into())),
                                _ => {
                                    if let Some(p) = v.last_mut() {
                                        if !p.1.is_empty() {
                                            p.1.push_str(", ");
                                        }
                                        p.1.push_str(l.trim().trim_start_matches("- "));
                                    }
                                }
                            }
                        }
                        b.push(Kind::Meta(v), r);
                    }
                }
                _ => {}
            },
            Event::Text(t) => {
                if let Some(c) = &mut code {
                    c.1.push_str(&t);
                } else if let Some(m) = &mut meta {
                    m.push_str(&t);
                } else {
                    b.plain(&t);
                }
            }
            Event::Code(t) => b.text(&t, CODE),
            Event::Html(t) => match &mut html {
                Some(h) => h.push_str(&t),
                None => b.html_block(&t, r),
            },
            Event::InlineHtml(t) => b.html_tag(&t),
            Event::InlineMath(t) => {
                let m = math(&t);
                b.atom(&m, &text[r.clone()], 0);
            }
            Event::DisplayMath(t) => {
                let m = math(&t);
                b.complex = true;
                b.text(&format!("\u{2}{m}\u{2}"), 0);
            }
            Event::SoftBreak => b.text(" ", 0),
            Event::HardBreak => b.inl.push(Inl::Br),
            Event::Rule => b.push(Kind::Rule, r),
            Event::FootnoteReference(l) => {
                let n = foot_n(&mut foots, &l);
                let k = b.add_link(&format!("#fn-{n}"));
                b.link.push(Some(k));
                b.atom(&n.to_string(), &text[r.clone()], 0);
                b.link.pop();
            }
            Event::TaskListMarker(c) => {
                if let Some(Frame::Item { task, .. }) = b.stack.last_mut() {
                    *task = Some((c, r.start));
                }
            }
        }
    }
    b.flush_implicit(b.text.len());
    while b.stack.len() > 1 {
        if matches!(b.stack.last(), Some(Frame::Details { .. })) {
            b.close_details(text.len());
        } else {
            b.stack.pop();
        }
    }
    let blocks = match b.stack.pop() {
        Some(Frame::Root(v)) => v,
        _ => vec![],
    };
    Tree { blocks, links: b.links, meta: b.meta }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn txt(v: &[Inl]) -> String {
        v.iter()
            .map(|x| match x {
                Inl::Text { s, .. } => s.clone(),
                Inl::Img { url, .. } => format!("<{url}>"),
                Inl::Br => "\n".into(),
                Inl::Atom { show, .. } => show.clone(),
            })
            .collect()
    }
    #[test]
    fn gfm() {
        let t = parse("---\ntitle: X\n---\n\n# Hai *dunia*\n\n> [!NOTE]\n> isi\n\n- [x] a\n- [ ] b\n  - c\n\n| a | b |\n|---|:-:|\n| 1 | `2` |\n\nlihat https://x.io/a_b). [^1]\n\n[^1]: kaki\n\n$$x^2$$\n\n~~s~~ :rocket:");
        let k: Vec<String> = t.blocks.iter().map(|b| format!("{:?}", b.kind).split(['(', ' ', '{']).next().unwrap().to_string()).collect();
        assert_eq!(k, ["Meta", "Heading", "Quote", "List", "Table", "Para", "Foot", "Math", "Para"]);
        if let Kind::List { items, tight, .. } = &t.blocks[3].kind {
            assert!(*tight);
            assert_eq!(items[0].task, Some((true, t_off("---\ntitle: X\n---\n\n# Hai *dunia*\n\n> [!NOTE]\n> isi\n\n- "))));
            assert_eq!(items[1].blocks.len(), 2);
        }
        assert!(t.links.contains(&"https://x.io/a_b".to_string()), "{:?}", t.links);
        if let Kind::Para(v, _) = &t.blocks[8].kind {
            assert_eq!(txt(v), "s 🚀");
        }
        if let Kind::Math(m) = &t.blocks[7].kind {
            assert_eq!(m, "x²");
        }
    }
    fn t_off(s: &str) -> usize {
        s.len()
    }
    #[test]
    fn html() {
        let t = parse("<p align=\"center\"><img src=\"a b.png\" width=\"120\" alt=\"x\"></p>\n\n<details><summary>Ring</summary>\n\nisi **tebal**\n\n</details>\n\nx<br>y <kbd>Ctrl</kbd>\n\n<!-- k -->\n");
        assert_eq!(t.blocks.len(), 3, "{:#?}", t.blocks);
        assert!(matches!(&t.blocks[0].kind, Kind::Para(v, Al::Center) if matches!(&v[0], Inl::Img { w: Some(w), .. } if *w == 120.0)));
        assert!(matches!(&t.blocks[1].kind, Kind::Details(s, b, false) if txt(s) == "Ring" && b.len() == 1));
        if let Kind::Para(v, _) = &t.blocks[2].kind {
            assert_eq!(txt(v), "x\ny Ctrl");
        }
    }
    #[test]
    fn mathy() {
        assert_eq!(math("\\frac{a+b}{2} \\leq \\sqrt{x_1}"), "(a+b)/2 ≤ √(x₁)");
        assert_eq!(math("x^{"), "x");
    }
    #[test]
    fn robust() {
        // tidak boleh panic pada masukan ganjil
        for s in ["<", "<p", "<details>", "<details><summary>x", "</details>", "- \n  <details>\n- b", "<a href=é>é</a>", "|a|\n|-|\n", "[^", ">", "<h1 align=center>é</h1>", "<div><p>x</div>", "$$", ":a:b:", "<!-- é", "> - <details>\n> x"] {
            parse(s);
        }
    }
}
