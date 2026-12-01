//! Dekode kode karakter PDF ke Unicode: ToUnicode, pengodean dasar, Differences, nama glif.
use super::{arr, dict, int, name, num, res, stream};
use lopdf::{Dictionary, Document, Object};
use std::collections::HashMap;

#[derive(Default)]
pub struct Font {
    to_uni: HashMap<u32, String>,
    /// (panjang byte, awal, akhir) dari codespace
    spaces: Vec<(usize, u32, u32)>,
    pub cid: bool,
    table: Vec<Option<String>>,
    widths: HashMap<u32, f64>,
    default_w: f64,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    /// FontMatrix Type3: skala lebar
    pub wscale: f64,
}

pub struct Glyph {
    pub text: String,
    pub w: f64,
    pub space: bool,
    pub known: bool,
}

impl Font {
    pub fn load(doc: &Document, f: &Dictionary) -> Font {
        let mut o = Font { wscale: 0.001, default_w: 500.0, ..Default::default() };
        let sub = name(doc, f, b"Subtype").unwrap_or_default();
        o.cid = sub == "Type0";
        let desc_font = if o.cid { arr(doc, f, b"DescendantFonts").and_then(|a| a.first()).and_then(|x| res(doc, x).as_dict().ok()) } else { None };
        let fd = dict(doc, desc_font.unwrap_or(f), b"FontDescriptor");
        let base = name(doc, f, b"BaseFont").or_else(|| fd.and_then(|d| name(doc, d, b"FontName"))).unwrap_or_default();
        let lower = base.to_lowercase();
        let flags = fd.and_then(|d| int(doc, d, b"Flags")).unwrap_or(0);
        let weight = fd.and_then(|d| int(doc, d, b"FontWeight")).unwrap_or(400);
        o.bold = ["bold", "black", "heavy", "semibold", "demi"].iter().any(|k| lower.contains(k)) || weight >= 600 || flags & (1 << 18) != 0 || lower.contains("cmbx");
        o.italic = lower.contains("italic") || lower.contains("oblique") || flags & 64 != 0 || lower.contains("cmti");
        o.mono = flags & 1 != 0 || ["courier", "consol", "mono", "menlo", "cmtt", "lucon"].iter().any(|k| lower.contains(k));
        if let Some(s) = f.get(b"ToUnicode").ok().and_then(|x| stream(doc, x)) {
            if let Ok(c) = s.get_plain_content_with_limit(64 << 20) {
                o.parse_cmap(&c);
            }
        }
        if let Some(df) = desc_font {
            o.default_w = int(doc, df, b"DW").unwrap_or(1000) as f64;
            if let Some(w) = arr(doc, df, b"W") {
                let mut i = 0;
                while i < w.len() {
                    let Some(a) = num(res(doc, &w[i])) else { break };
                    match w.get(i + 1).map(|x| res(doc, x)) {
                        Some(Object::Array(l)) => {
                            for (k, v) in l.iter().enumerate() {
                                o.widths.insert(a as u32 + k as u32, num(res(doc, v)).unwrap_or(1000.0));
                            }
                            i += 2;
                        }
                        Some(b) => {
                            let (b, v) = (num(b).unwrap_or(a), w.get(i + 2).and_then(|x| num(res(doc, x))).unwrap_or(1000.0));
                            for c in (a as u32..=b as u32).take(70000) {
                                o.widths.insert(c, v);
                            }
                            i += 3;
                        }
                        None => break,
                    }
                }
            }
            // Identity-H tanpa ToUnicode: pakai cmap TrueType tertanam secara terbalik
            if o.to_uni.is_empty() {
                if let Some(b) = fd.and_then(|d| d.get(b"FontFile2").ok()).and_then(|x| stream(doc, x)).and_then(|s| s.get_plain_content_with_limit(64 << 20).ok()) {
                    o.to_uni = reverse_cmap(&b);
                }
            }
        } else {
            let first = int(doc, f, b"FirstChar").unwrap_or(0);
            if let Some(w) = arr(doc, f, b"Widths") {
                for (k, v) in w.iter().enumerate() {
                    if let Some(v) = num(res(doc, v)) {
                        o.widths.insert((first + k as i64) as u32, v);
                    }
                }
            }
            if let Some(m) = fd.and_then(|d| d.get(b"MissingWidth").ok()).and_then(|x| num(res(doc, x))) {
                o.default_w = m;
            }
            if o.widths.is_empty() {
                o.default_w = if o.mono { 600.0 } else { 0.0 }; // 0 = taksir per karakter
            }
            if sub == "Type3" {
                if let Some(m) = arr(doc, f, b"FontMatrix").and_then(|a| a.first()).and_then(|x| num(res(doc, x))) {
                    o.wscale = m.abs();
                }
            }
            o.table = base_table(doc, f, &lower);
        }
        o
    }

    fn width(&self, code: u32, t: &str) -> f64 {
        if let Some(w) = self.widths.get(&code) {
            return *w;
        }
        if self.default_w > 0.0 {
            return self.default_w;
        }
        match t.chars().next().unwrap_or('n') {
            'i' | 'l' | 'j' | '\'' | '.' | ',' | ':' | ';' | '|' | '!' | 'I' | ' ' => 278.0,
            'f' | 't' | 'r' | '(' | ')' | '-' => 333.0,
            'm' | 'M' | 'W' => 850.0,
            c if c.is_uppercase() => 680.0,
            _ => 545.0,
        }
    }

    pub fn decode(&self, b: &[u8]) -> Vec<Glyph> {
        let mut v = Vec::new();
        let mut i = 0;
        while i < b.len() {
            let (code, len) = if self.cid { self.next_cid(&b[i..]) } else { (b[i] as u32, 1) };
            i += len;
            let t = match self.to_uni.get(&code) {
                Some(s) if s != "\u{fffd}" && s != "\0" => Some(s.clone()),
                _ if self.cid => None,
                _ => self.table.get(code as usize).cloned().flatten(),
            };
            let known = t.is_some();
            let text: String = t.unwrap_or_else(|| "\u{fffd}".into()).chars().flat_map(unligature).collect();
            v.push(Glyph { w: self.width(code, &text) * self.wscale, space: len == 1 && code == 32, text, known });
        }
        v
    }

    fn next_cid(&self, b: &[u8]) -> (u32, usize) {
        for n in 1..=b.len().min(4) {
            let c = b[..n].iter().fold(0u32, |a, x| (a << 8) | *x as u32);
            if self.spaces.iter().any(|s| s.0 == n && c >= s.1 && c <= s.2) {
                return (c, n);
            }
        }
        if b.len() >= 2 {
            (((b[0] as u32) << 8) | b[1] as u32, 2)
        } else {
            (b[0] as u32, 1)
        }
    }

    fn parse_cmap(&mut self, c: &[u8]) {
        #[derive(Debug)]
        enum T {
            Hex(Vec<u8>),
            Open,
            Close,
            Word(Vec<u8>),
        }
        let mut toks: Vec<T> = Vec::new();
        let mut i = 0;
        while i < c.len() {
            match c[i] {
                b'<' if c.get(i + 1) != Some(&b'<') => {
                    let e = c[i..].iter().position(|x| *x == b'>').map(|p| i + p).unwrap_or(c.len());
                    let h: Vec<u8> = c[i + 1..e].iter().filter_map(|x| (*x as char).to_digit(16).map(|d| d as u8)).collect();
                    toks.push(T::Hex(h.chunks(2).map(|p| p[0] << 4 | p.get(1).copied().unwrap_or(0)).collect()));
                    i = e + 1;
                }
                b'[' => {
                    toks.push(T::Open);
                    i += 1;
                }
                b']' => {
                    toks.push(T::Close);
                    i += 1;
                }
                b'%' => i += c[i..].iter().position(|x| *x == b'\n' || *x == b'\r').unwrap_or(c.len() - i),
                x if x.is_ascii_whitespace() || x == b'<' || x == b'>' => i += 1,
                _ => {
                    let e = c[i..].iter().position(|x| x.is_ascii_whitespace() || matches!(x, b'<' | b'[' | b']' | b'>')).map(|p| i + p).unwrap_or(c.len());
                    toks.push(T::Word(c[i..e.max(i + 1)].to_vec()));
                    i = e.max(i + 1);
                }
            }
        }
        let n = |b: &[u8]| b.iter().take(4).fold(0u32, |a, x| (a << 8) | *x as u32);
        let uni = |b: &[u8]| -> String {
            if b.len() == 1 {
                return (b[0] as char).to_string();
            }
            let u: Vec<u16> = b.chunks_exact(2).map(|p| u16::from_be_bytes([p[0], p[1]])).collect();
            String::from_utf16_lossy(&u)
        };
        let mut mode = 0;
        let mut k = 0;
        while k < toks.len() {
            match &toks[k] {
                T::Word(w) => {
                    mode = match w.as_slice() {
                        b"begincodespacerange" => 1,
                        b"beginbfchar" => 2,
                        b"beginbfrange" => 3,
                        x if x.starts_with(b"end") => 0,
                        _ => mode,
                    };
                    k += 1;
                }
                T::Hex(a) if mode == 1 => {
                    if let Some(T::Hex(b)) = toks.get(k + 1) {
                        self.spaces.push((a.len(), n(a), n(b)));
                    }
                    k += 2;
                }
                T::Hex(a) if mode == 2 => {
                    if let Some(T::Hex(b)) = toks.get(k + 1) {
                        self.to_uni.insert(n(a), uni(b));
                    }
                    k += 2;
                }
                T::Hex(a) if mode == 3 => {
                    let (a, b) = (n(a), if let Some(T::Hex(b)) = toks.get(k + 1) { n(b) } else { 0 });
                    match toks.get(k + 2) {
                        Some(T::Hex(d)) => {
                            let mut d = d.clone();
                            for c in (a..=b).take(70000) {
                                self.to_uni.insert(c, uni(&d));
                                // naikkan nilai unit terakhir
                                for x in d.iter_mut().rev() {
                                    let (v, o) = x.overflowing_add(1);
                                    *x = v;
                                    if !o {
                                        break;
                                    }
                                }
                            }
                            k += 3;
                        }
                        Some(T::Open) => {
                            k += 3;
                            let mut c = a;
                            while let Some(T::Hex(d)) = toks.get(k) {
                                self.to_uni.insert(c, uni(d));
                                c += 1;
                                k += 1;
                            }
                        }
                        _ => k += 3,
                    }
                }
                _ => k += 1,
            }
        }
    }
}

fn unligature(c: char) -> Vec<char> {
    match c {
        '\u{fb00}' => vec!['f', 'f'],
        '\u{fb01}' => vec!['f', 'i'],
        '\u{fb02}' => vec!['f', 'l'],
        '\u{fb03}' => vec!['f', 'f', 'i'],
        '\u{fb04}' => vec!['f', 'f', 'l'],
        '\u{fb05}' | '\u{fb06}' => vec!['s', 't'],
        '\u{a0}' | '\u{2002}' | '\u{2003}' | '\u{2009}' | '\t' => vec![' '],
        '\u{ad}' | '\u{2010}' | '\u{2011}' => vec!['-'],
        '\u{f0b7}' | '\u{f0a7}' | '\u{f0d8}' => vec!['•'],
        '\u{f020}'..='\u{f07e}' => vec![char::from_u32(c as u32 - 0xf000).unwrap()],
        c if c.is_control() => vec![],
        c => vec![c],
    }
}

fn base_table(doc: &Document, f: &Dictionary, lower: &str) -> Vec<Option<String>> {
    let enc = f.get(b"Encoding").ok().map(|o| res(doc, o));
    let base_name = match enc {
        Some(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        Some(Object::Dictionary(d)) => name(doc, d, b"BaseEncoding").unwrap_or_default(),
        _ => String::new(),
    };
    let symbolic = lower.contains("symbol") || lower.contains("dingbat") || lower.contains("wingding");
    let mut t: Vec<Option<String>> = (0..256u32)
        .map(|c| {
            if c < 32 {
                return None;
            }
            let b = [c as u8];
            let s = match base_name.as_str() {
                "MacRomanEncoding" => encoding_rs::MACINTOSH.decode_without_bom_handling(&b).0.into_owned(),
                _ => encoding_rs::WINDOWS_1252.decode_without_bom_handling(&b).0.into_owned(),
            };
            Some(s)
        })
        .collect();
    if symbolic && base_name.is_empty() {
        if lower.contains("symbol") {
            for (c, g) in ("abgdezhqiklmnxoprstufcyw".chars()).zip("αβγδεζηθικλμνξοπρστυφχψω".chars()) {
                t[c as usize] = Some(g.to_string());
            }
        }
        for (c, g) in [(0xb7u8, "•"), (0xa7, "▪"), (0xd8, "➢"), (0xfc, "✓"), (0x6c, "●"), (0x6e, "■"), (0x71, "❑"), (0x76, "❖")] {
            if lower.contains("wingding") || c == 0xb7 {
                t[c as usize] = Some(g.into());
            }
        }
    }
    if base_name.is_empty() && !symbolic {
        // StandardEncoding / bawaan font: kutip tipografis
        for (c, s) in [(0x27u8, "’"), (0x60, "‘"), (0xaa, "“"), (0xba, "”"), (0xae, "fi"), (0xaf, "fl"), (0xb1, "–"), (0xd0, "—"), (0xb7, "•"), (0xbc, "…")] {
            if f.get(b"FontDescriptor").is_ok() && c >= 0x80 {
                t[c as usize] = Some(s.into());
            }
        }
    }
    if let Some(Object::Dictionary(d)) = enc {
        if let Some(a) = arr(doc, d, b"Differences") {
            let mut c = 0usize;
            for x in a {
                match res(doc, x) {
                    Object::Integer(i) => c = (*i).max(0) as usize,
                    Object::Name(n) => {
                        if c < 256 {
                            t[c] = glyph_name(&String::from_utf8_lossy(n)).or_else(|| t[c].take().filter(|_| c >= 32 && c < 127));
                        }
                        c += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    t
}

const NAMES: &str = "space=  exclam=! quotedbl=\" numbersign=# dollar=$ percent=% ampersand=& quotesingle=' parenleft=( parenright=) asterisk=* plus=+ comma=, hyphen=- minus=− period=. slash=/ zero=0 one=1 two=2 three=3 four=4 five=5 six=6 seven=7 eight=8 nine=9 colon=: semicolon=; less=< equal== greater=> question=? at=@ bracketleft=[ backslash=\\ bracketright=] asciicircum=^ underscore=_ grave=` braceleft={ bar=| braceright=} asciitilde=~ quoteleft=‘ quoteright=’ quotedblleft=“ quotedblright=” quotesinglbase=‚ quotedblbase=„ bullet=• endash=– emdash=— ellipsis=… fi=fi fl=fl ff=ff ffi=ffi ffl=ffl dagger=† daggerdbl=‡ florin=ƒ fraction=⁄ guilsinglleft=‹ guilsinglright=› guillemotleft=« guillemotright=» perthousand=‰ trademark=™ copyright=© registered=® degree=° plusminus=± multiply=× divide=÷ section=§ paragraph=¶ periodcentered=· cent=¢ sterling=£ yen=¥ Euro=€ currency=¤ brokenbar=¦ dieresis=¨ ordfeminine=ª ordmasculine=º logicalnot=¬ macron=¯ acute=´ mu=µ cedilla=¸ onesuperior=¹ twosuperior=² threesuperior=³ onequarter=¼ onehalf=½ threequarters=¾ exclamdown=¡ questiondown=¿ germandbls=ß AE=Æ ae=æ OE=Œ oe=œ Oslash=Ø oslash=ø Eth=Ð eth=ð Thorn=Þ thorn=þ Lslash=Ł lslash=ł dotlessi=ı circumflex=ˆ tilde=˜ caron=ˇ ring=˚ alpha=α beta=β gamma=γ delta=δ epsilon=ε theta=θ lambda=λ pi=π sigma=σ phi=φ omega=ω Omega=Ω Delta=Δ Sigma=Σ infinity=∞ notequal=≠ lessequal=≤ greaterequal=≥ approxequal=≈ summation=∑ product=∏ integral=∫ partialdiff=∂ radical=√ arrowright=→ arrowleft=← arrowup=↑ arrowdown=↓ checkmark=✓ nbspace=  softhyphen=- sfthyphen=-";

fn glyph_name(n: &str) -> Option<String> {
    use std::sync::OnceLock;
    static M: OnceLock<HashMap<String, String>> = OnceLock::new();
    let m = M.get_or_init(|| {
        let mut m: HashMap<String, String> = NAMES.split(' ').filter_map(|p| p.split_once('=')).map(|(a, b)| (a.to_string(), if b.is_empty() { " ".into() } else { b.to_string() })).collect();
        m.insert("equal".into(), "=".into());
        let acc = [("acute", "áéíóúýćńśźÁÉÍÓÚÝĆŃŚŹ"), ("grave", "àèìòùÀÈÌÒÙ"), ("circumflex", "âêîôûÂÊÎÔÛ"), ("dieresis", "äëïöüÿÄËÏÖÜŸ"), ("tilde", "ãñõÃÑÕ"), ("caron", "čďěňřšťžČĎĚŇŘŠŤŽ"), ("ring", "åůÅŮ"), ("cedilla", "çşÇŞ"), ("ogonek", "ąęĄĘ")];
        for (a, cs) in acc {
            for c in cs.chars() {
                let base = match c {
                    'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ą' => 'a',
                    'é' | 'è' | 'ê' | 'ë' | 'ě' | 'ę' => 'e',
                    'í' | 'ì' | 'î' | 'ï' => 'i',
                    'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
                    'ú' | 'ù' | 'û' | 'ü' | 'ů' => 'u',
                    'ý' | 'ÿ' => 'y',
                    'ć' | 'č' | 'ç' => 'c',
                    'ń' | 'ñ' | 'ň' => 'n',
                    'ś' | 'š' | 'ş' => 's',
                    'ź' | 'ž' => 'z',
                    'ď' => 'd',
                    'ř' => 'r',
                    'ť' => 't',
                    'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' | 'Ą' => 'A',
                    'É' | 'È' | 'Ê' | 'Ë' | 'Ě' | 'Ę' => 'E',
                    'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
                    'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' => 'O',
                    'Ú' | 'Ù' | 'Û' | 'Ü' | 'Ů' => 'U',
                    'Ý' | 'Ÿ' => 'Y',
                    'Ć' | 'Č' | 'Ç' => 'C',
                    'Ń' | 'Ñ' | 'Ň' => 'N',
                    'Ś' | 'Š' | 'Ş' => 'S',
                    'Ź' | 'Ž' => 'Z',
                    'Ď' => 'D',
                    'Ř' => 'R',
                    _ => 'T',
                };
                m.insert(format!("{base}{a}"), c.to_string());
            }
        }
        m
    });
    if let Some(v) = m.get(n) {
        return Some(v.clone());
    }
    let mut ch = n.chars();
    if let (Some(c), None) = (ch.next(), ch.next()) {
        return Some(c.to_string());
    }
    if let Some((a, _)) = n.split_once('.') {
        if !a.is_empty() {
            return glyph_name(a);
        }
    }
    let hex = n.strip_prefix("uni").or_else(|| n.strip_prefix('u'))?;
    if hex.len() >= 4 && hex.is_ascii() {
        let h = if n.starts_with("uni") { &hex[..4] } else { hex };
        return u32::from_str_radix(h, 16).ok().and_then(char::from_u32).map(String::from);
    }
    None
}

/// glyph id -> Unicode dari tabel cmap TrueType (format 4 dan 12).
fn reverse_cmap(b: &[u8]) -> HashMap<u32, String> {
    fn go(b: &[u8]) -> Option<HashMap<u32, String>> {
        let u16a = |o: usize| b.get(o..o + 2).map(|x| u16::from_be_bytes([x[0], x[1]]) as usize);
        let u32a = |o: usize| b.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]) as usize);
        let n = u16a(4)?;
        let t = (0..n).find_map(|i| if b.get(12 + i * 16..16 + i * 16)? == b"cmap" { u32a(12 + i * 16 + 8) } else { None })?;
        let mut m = HashMap::new();
        for i in 0..u16a(t + 2)? {
            let s = t + u32a(t + 4 + i * 8 + 4)?;
            match u16a(s)? {
                4 => {
                    let sc = u16a(s + 6)? / 2;
                    for k in 0..sc {
                        let end = u16a(s + 14 + k * 2)?;
                        let start = u16a(s + 16 + sc * 2 + k * 2)?;
                        let delta = u16a(s + 16 + sc * 4 + k * 2)?;
                        let ro_at = s + 16 + sc * 6 + k * 2;
                        let ro = u16a(ro_at)?;
                        for c in start..=end {
                            if c == 0xFFFF {
                                break;
                            }
                            let g = if ro == 0 {
                                (c + delta) & 0xFFFF
                            } else {
                                match u16a(ro_at + ro + (c - start) * 2) {
                                    Some(0) | None => 0,
                                    Some(g) => (g + delta) & 0xFFFF,
                                }
                            };
                            if g != 0 {
                                if let Some(ch) = char::from_u32(c as u32) {
                                    m.entry(g as u32).or_insert_with(|| ch.to_string());
                                }
                            }
                        }
                    }
                }
                12 => {
                    for k in 0..u32a(s + 12)?.min(100_000) {
                        let o = s + 16 + k * 12;
                        let (a, z, g) = (u32a(o)?, u32a(o + 4)?, u32a(o + 8)?);
                        for c in a..=z.min(a + 70000) {
                            if let Some(ch) = char::from_u32(c as u32) {
                                m.entry((g + c - a) as u32).or_insert_with(|| ch.to_string());
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Some(m)
    }
    go(b).unwrap_or_default()
}
