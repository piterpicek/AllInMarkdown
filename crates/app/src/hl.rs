//! Penyorot sintaks ringan per baris: Markdown untuk editor, kode umum untuk pratinjau.
use crate::theme::Pal;
use eframe::egui::Color32;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct St {
    pub color: Color32,
    pub bold: bool,
    pub strike: bool,
    pub bg: bool,
}

/// Keadaan awal baris: 0 biasa, 1 blok ```; 2 blok ~~~; 3 front matter; 4 komentar HTML
pub fn states(lines: &[String], markdown: bool) -> Vec<u8> {
    let mut v = Vec::with_capacity(lines.len());
    let mut s = 0u8;
    let mut fence_len = 0;
    for (i, l) in lines.iter().enumerate() {
        v.push(s);
        if !markdown {
            continue;
        }
        let t = l.trim_start();
        let run = |c: char| t.chars().take_while(|x| *x == c).count();
        match s {
            0 => {
                if i == 0 && l.trim_end() == "---" {
                    s = 3;
                } else if run('`') >= 3 && !t[run('`')..].contains('`') {
                    s = 1;
                    fence_len = run('`');
                } else if run('~') >= 3 {
                    s = 2;
                    fence_len = run('~');
                } else if let Some(k) = t.rfind("<!--") {
                    if !t[k..].contains("-->") {
                        s = 4;
                    }
                }
            }
            1 if run('`') >= fence_len && t.trim_end().chars().all(|c| c == '`') => s = 0,
            2 if run('~') >= fence_len && t.trim_end().chars().all(|c| c == '~') => s = 0,
            3 if l.trim_end() == "---" => s = 0,
            4 if l.contains("-->") => s = 0,
            _ => {}
        }
    }
    v
}

/// Potongan (awal, akhir, gaya) yang menutup seluruh baris.
pub fn markdown(l: &str, state: u8, p: &Pal) -> Vec<(usize, usize, St)> {
    let base = St { color: p.fg, bold: false, strike: false, bg: false };
    let muted = St { color: p.muted, ..base };
    let code = St { color: p.code, ..base };
    let all = |s: St| vec![(0, l.len(), s)];
    let t = l.trim_start();
    let ind = l.len() - t.len();
    match state {
        1 | 2 => return all(if (state == 1 && t.starts_with("```")) || (state == 2 && t.starts_with("~~~")) { muted } else { code }),
        3 | 4 => return all(St { color: p.comment, ..base }),
        _ => {}
    }
    if t.starts_with("```") || t.starts_with("~~~") {
        return all(muted);
    }
    let h = t.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&h) && ind < 4 && (t.len() == h || t[h..].starts_with(' ')) {
        return vec![(0, ind + h, St { color: p.keyword, bold: true, ..base }), (ind + h, l.len(), St { color: p.head, bold: true, ..base })];
    }
    let bare: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    if bare.len() >= 3 && (bare.chars().all(|c| c == '-') || bare.chars().all(|c| c == '*') || bare.chars().all(|c| c == '_') || bare.chars().all(|c| c == '=')) {
        return all(muted);
    }
    let mut v: Vec<(usize, usize, St)> = Vec::new();
    let mut i = 0;
    let mut line = base;
    // kutipan dan penanda daftar di awal
    let b = l.as_bytes();
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t' || b[i] == b'>') {
        if b[i] == b'>' {
            line.color = p.muted;
        }
        i += 1;
    }
    if i > 0 {
        v.push((0, i, St { color: p.tip, ..base }));
    }
    let r = &l[i..];
    let dg = r.chars().take_while(|c| c.is_ascii_digit()).count();
    let mk = if r.starts_with("- ") || r.starts_with("* ") || r.starts_with("+ ") {
        2
    } else if dg > 0 && dg < 10 && (r[dg..].starts_with(". ") || r[dg..].starts_with(") ")) {
        dg + 2
    } else {
        0
    };
    if mk > 0 {
        v.push((i, i + mk, St { color: p.keyword, bold: true, ..base }));
        i += mk;
        for m in ["[ ] ", "[x] ", "[X] "] {
            if l[i..].starts_with(m) {
                v.push((i, i + 4, St { color: p.important, bold: true, ..base }));
                i += 4;
                break;
            }
        }
    }
    inline(l, i, line, p, &mut v);
    if v.is_empty() {
        v.push((0, l.len(), base));
    }
    v
}

fn inline(l: &str, from: usize, base: St, p: &Pal, v: &mut Vec<(usize, usize, St)>) {
    let b = l.as_bytes();
    let mut i = from;
    let mut plain = from;
    let push = |v: &mut Vec<(usize, usize, St)>, plain: &mut usize, a: usize, e: usize, s: St| {
        if *plain < a {
            v.push((*plain, a, base));
        }
        v.push((a, e, s));
        *plain = e;
    };
    while i < b.len() {
        match b[i] {
            b'\\' if i + 1 < b.len() && b[i + 1].is_ascii_punctuation() => i += 2,
            b'`' => {
                let n = b[i..].iter().take_while(|c| **c == b'`').count();
                let close = l[i + n..].find(&l[i..i + n]);
                match close {
                    Some(k) => {
                        let e = i + n + k + n;
                        push(v, &mut plain, i, e, St { color: p.code, bg: true, ..base });
                        i = e;
                    }
                    None => i += n,
                }
            }
            b'*' | b'_' | b'~' => {
                let c = b[i];
                let n = b[i..].iter().take_while(|x| **x == c).count().min(3);
                let pre_word = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] >= 128);
                let ok = if c == b'~' { n == 2 } else { !(c == b'_' && pre_word) };
                let d = &l[i..i + n];
                if ok && l[i + n..].chars().next().map(|x| !x.is_whitespace()).unwrap_or(false) {
                    if let Some(k) = l[i + n..].find(d).filter(|k| *k > 0) {
                        let e = i + n + k + n;
                        let s = if c == b'~' { St { strike: true, ..base } } else { St { bold: n >= 2, color: if n == 1 || n == 3 { p.important } else { base.color }, ..base } };
                        push(v, &mut plain, i, e, s);
                        i = e;
                        continue;
                    }
                }
                i += n;
            }
            b'[' | b'!' if b[i] == b'[' || b.get(i + 1) == Some(&b'[') => {
                let st = if b[i] == b'!' { i + 1 } else { i };
                let mut depth = 0;
                let mut e = None;
                for k in st..b.len() {
                    match b[k] {
                        b'[' => depth += 1,
                        b']' => {
                            depth -= 1;
                            if depth == 0 {
                                e = Some(k);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                match e {
                    Some(e) if b.get(e + 1) == Some(&b'(') => {
                        if let Some(k) = l[e + 1..].find(')') {
                            let f = e + 1 + k + 1;
                            push(v, &mut plain, i, e + 1, St { color: p.link, ..base });
                            push(v, &mut plain, e + 1, f, St { color: p.string, ..base });
                            i = f;
                            continue;
                        }
                        i = e + 1;
                    }
                    Some(e) if b.get(e + 1) == Some(&b'[') || b.get(e + 1) == Some(&b':') || b.get(st + 1) == Some(&b'^') => {
                        push(v, &mut plain, i, e + 1, St { color: p.link, ..base });
                        i = e + 1;
                    }
                    _ => i += 1,
                }
            }
            b'<' => match l[i..].find('>') {
                Some(k) if b.get(i + 1).map(|c| c.is_ascii_alphabetic() || *c == b'/' || *c == b'!').unwrap_or(false) => {
                    push(v, &mut plain, i, i + k + 1, St { color: p.comment, ..base });
                    i += k + 1;
                }
                _ => i += 1,
            },
            b'h' if l[i..].starts_with("http://") || l[i..].starts_with("https://") => {
                let e = i + l[i..].find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | '"' | '|')).unwrap_or(l.len() - i);
                push(v, &mut plain, i, e, St { color: p.link, ..base });
                i = e;
            }
            b'|' => {
                push(v, &mut plain, i, i + 1, St { color: p.muted, ..base });
                i += 1;
            }
            _ => i += 1,
        }
    }
    if plain < l.len() {
        v.push((plain, l.len(), base));
    }
}

const KW: &str = " fn let mut pub use mod struct enum impl trait match if else for while loop return break continue in as const static async await move ref self Self super crate type where unsafe dyn def class import from pass raise try except finally with lambda yield not and or is None True False function var new this throw catch switch case default do typeof instanceof export extends interface public private protected void int float double bool char string long short unsigned package func go defer chan map range nil true false null undefined echo fi then done elif local end begin select insert update delete where join on group order by create table into values set drop alter primary key namespace using override virtual abstract sealed readonly goto sizeof typedef include define ";

/// Baris kode dalam editor, sadar komentar blok.
pub fn code_line(line: &str, l: &crate::lang::Lang, state: u8, p: &Pal) -> Vec<(usize, usize, St)> {
    let st = |c: Color32| St { color: c, bold: c == p.keyword, strike: false, bg: false };
    let mut out = Vec::new();
    let (mut i, mut inside) = (0, state == 5);
    let Some((a, z)) = l.block else {
        return code(line, l.id, p).into_iter().map(|x| (x.0, x.1, st(x.2))).collect();
    };
    loop {
        if inside {
            match line[i..].find(z) {
                Some(k) => {
                    out.push((i, i + k + z.len(), st(p.comment)));
                    i += k + z.len();
                    inside = false;
                }
                None => {
                    out.push((i, line.len(), st(p.comment)));
                    break;
                }
            }
        } else {
            let k = line[i..].find(a).filter(|k| {
                let pre = &line[i..i + k];
                !(!l.line.is_empty() && pre.contains(l.line)) && pre.matches('"').count() % 2 == 0
            });
            let end = k.map(|k| i + k).unwrap_or(line.len());
            out.extend(code(&line[i..end], l.id, p).into_iter().map(|x| (x.0 + i, x.1 + i, st(x.2))));
            match k {
                Some(_) => {
                    i = end;
                    // buka komentar: cari penutup setelah pembukanya
                    match line[i + a.len()..].find(z) {
                        Some(q) => {
                            let e = i + a.len() + q + z.len();
                            out.push((i, e, st(p.comment)));
                            i = e;
                        }
                        None => {
                            out.push((i, line.len(), st(p.comment)));
                            break;
                        }
                    }
                }
                None => break,
            }
        }
    }
    out
}

/// Penyorotan kode generik untuk blok berpagar.
pub fn code(line: &str, lang: &str, p: &Pal) -> Vec<(usize, usize, Color32)> {
    let l = lang.to_lowercase();
    if matches!(l.as_str(), "" | "text" | "txt" | "plain" | "plaintext" | "console" | "output") {
        return vec![(0, line.len(), p.fg)];
    }
    if l == "diff" || l == "patch" {
        let c = if line.starts_with('+') {
            p.tip
        } else if line.starts_with('-') {
            p.caution
        } else if line.starts_with('@') {
            p.important
        } else {
            p.fg
        };
        return vec![(0, line.len(), c)];
    }
    let hash = matches!(l.as_str(), "python" | "py" | "sh" | "bash" | "shell" | "yaml" | "yml" | "toml" | "ruby" | "rb" | "powershell" | "ps1" | "dockerfile" | "makefile" | "r" | "perl" | "ini" | "conf");
    let dash = matches!(l.as_str(), "sql" | "lua" | "haskell");
    let sql = l == "sql";
    let markup = matches!(l.as_str(), "html" | "xml" | "svg");
    let b = line.as_bytes();
    let mut v = Vec::new();
    let (mut i, mut plain) = (0, 0);
    let flush = |v: &mut Vec<(usize, usize, Color32)>, plain: &mut usize, a: usize, e: usize, c: Color32| {
        if *plain < a {
            v.push((*plain, a, p.fg));
        }
        v.push((a, e, c));
        *plain = e;
    };
    while i < b.len() {
        let c = b[i];
        let cm = (hash && c == b'#' && (i == 0 || b[i - 1].is_ascii_whitespace())) || (dash && line[i..].starts_with("--")) || (!hash && !dash && !markup && (line[i..].starts_with("//") && (i == 0 || b[i - 1] != b':') || line[i..].starts_with("/*"))) || (markup && line[i..].starts_with("<!--"));
        if cm {
            flush(&mut v, &mut plain, i, line.len(), p.comment);
            break;
        }
        if c == b'"' || c == b'\'' || c == b'`' {
            let mut k = i + 1;
            while k < b.len() && b[k] != c {
                k += if b[k] == b'\\' { 2 } else { 1 };
            }
            // apostrof tunggal (lifetime Rust, kontraksi) bukan string
            if k >= b.len() && c == b'\'' {
                i += 1;
                continue;
            }
            let mut e = (k + 1).min(b.len());
            while !line.is_char_boundary(e) {
                e += 1;
            }
            flush(&mut v, &mut plain, i, e, p.string);
            i = e;
        } else if c.is_ascii_digit() && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_')) {
            let e = i + b[i..].iter().take_while(|x| x.is_ascii_alphanumeric() || **x == b'.' || **x == b'_').count();
            flush(&mut v, &mut plain, i, e, p.number);
            i = e;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let e = i + b[i..].iter().take_while(|x| x.is_ascii_alphanumeric() || **x == b'_').count();
            let w = &line[i..e];
            let w2 = if sql { w.to_lowercase() } else { w.to_string() };
            if !markup && KW.contains(&format!(" {w2} ")) {
                flush(&mut v, &mut plain, i, e, p.keyword);
            } else if markup && i > 0 && (b[i - 1] == b'<' || b[i - 1] == b'/') {
                flush(&mut v, &mut plain, i, e, p.code);
            } else if b.get(e) == Some(&b'(') || b.get(e) == Some(&b'!') && b.get(e + 1) == Some(&b'(') {
                flush(&mut v, &mut plain, i, e, p.important);
            } else if hash && matches!(b.get(e), Some(b':') | Some(b'=')) && line[..i].trim().is_empty() {
                flush(&mut v, &mut plain, i, e, p.code);
            }
            i = e;
        } else {
            i += 1;
        }
    }
    if plain < line.len() {
        v.push((plain, line.len(), p.fg));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::LIGHT;
    #[test]
    fn covers_line() {
        for l in ["", "# Judul", "> kutip **tebal** `kode` é", "- [x] tugas [a](b) ![g](x.png) ~~c~~ *m* _n_", "| a | b |", "tak_tutup **x `y [z", "\\*esc\\* <b>x</b> https://a.b/c)", "日本**太字**語", "1. satu", "![", "[^1]: kaki", "a\\"] {
            for s in 0..5 {
                let v = markdown(l, s, &LIGHT);
                let mut at = 0;
                for (a, b, _) in &v {
                    assert_eq!(*a, at, "{l:?} {v:?}");
                    assert!(l.is_char_boundary(*b));
                    at = *b;
                }
                assert_eq!(at, l.len(), "{l:?}");
            }
        }
        for l in ["let s = \"é\\\"x\"; // k", "fn a<'b>(x: &'b str)", "x = 'abc", "\"tak tutup\\"] {
            for g in crate::lang::LANGS {
                for st in [0, 5] {
                    let v = code_line(l, g, st, &LIGHT);
                    assert_eq!(v.iter().map(|x| x.1 - x.0).sum::<usize>(), l.len(), "{l} {}", g.id);
                }
            }
            for g in ["rust", "py", "sql", "html", "diff", ""] {
                let v = code(l, g, &LIGHT);
                assert_eq!(v.iter().map(|x| x.1 - x.0).sum::<usize>(), l.len());
                v.iter().for_each(|x| assert!(l.is_char_boundary(x.0) && l.is_char_boundary(x.1)));
            }
        }
    }
}
