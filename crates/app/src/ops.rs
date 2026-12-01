//! Operasi penyuntingan Markdown di atas Buffer.
use crate::buffer::{Buffer, Pos, Sel};

/// Bungkus / lepas seleksi dengan penanda, misal `**`.
pub fn toggle_wrap(b: &mut Buffer, l: &str, r: &str) {
    if b.sel.is_empty() {
        let (a, e) = b.word_at(b.sel.cur);
        if a < e && b.slice(a, e).chars().all(|c| c.is_alphanumeric() || c == '_') {
            b.sel = Sel { anchor: a, cur: e };
        }
    }
    let (mut s, mut e) = b.sel.range();
    // spasi tepi tak boleh ikut dibungkus
    if s.line == e.line {
        let t = b.slice(s, e);
        if !t.trim().is_empty() {
            s.col += t.len() - t.trim_start().len();
            e.col -= t.len() - t.trim_end().len();
        }
    }
    let t = b.slice(s, e);
    b.begin();
    if t.len() >= l.len() + r.len() && t.starts_with(l) && t.ends_with(r) && !(l == "*" && t.starts_with("**")) {
        let inner = t[l.len()..t.len() - r.len()].to_string();
        let e2 = b.replace(s, e, &inner);
        b.sel = Sel { anchor: s, cur: e2 };
    } else {
        let before = b.lines[s.line][..s.col].ends_with(l);
        let after = b.lines[e.line][e.col..].starts_with(r);
        let deeper = l == "*" && b.lines[s.line][..s.col].ends_with("**") && !b.lines[s.line][..s.col].ends_with("***");
        if before && after && !deeper {
            let s2 = Pos::new(s.line, s.col - l.len());
            let e2 = Pos::new(e.line, e.col + r.len());
            let k = b.replace(s2, e2, &t);
            b.sel = Sel { anchor: s2, cur: k };
        } else {
            b.replace(s, e, &format!("{l}{t}{r}"));
            let a = Pos::new(s.line, s.col + l.len());
            let c = if s.line == e.line { Pos::new(e.line, e.col + l.len()) } else { e };
            b.sel = Sel { anchor: a, cur: c };
        }
    }
    b.commit(false);
}

fn line_span(b: &Buffer) -> (usize, usize) {
    let (s, e) = b.sel.range();
    let last = if e.line > s.line && e.col == 0 { e.line - 1 } else { e.line };
    (s.line, last)
}

/// Terapkan f ke tiap baris terseleksi sebagai satu langkah undo.
pub fn map_lines(b: &mut Buffer, f: impl Fn(usize, &str) -> String) {
    let (a, z) = line_span(b);
    let new: Vec<String> = (a..=z).map(|i| f(i - a, &b.lines[i])).collect();
    let single = b.sel.is_empty();
    let (len0, col) = (b.lines[a].len() as isize, b.sel.cur.col as isize);
    let d = new[0].len() as isize - len0;
    b.begin();
    let end = Pos::new(z, b.lines[z].len());
    let e = b.replace(Pos::new(a, 0), end, &new.join("\n"));
    b.sel = if single { Sel::at(b.clamp(Pos::new(a, (col + d).max(0) as usize))) } else { Sel { anchor: Pos::new(a, 0), cur: e } };
    b.commit(false);
}

pub fn indent_of(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

/// Panjang penanda daftar/kutipan/judul setelah indentasi.
pub fn marker(t: &str) -> usize {
    let h = t.chars().take_while(|c| *c == '#').count();
    if h > 0 && h < 7 && t[h..].starts_with(' ') {
        return h + 1;
    }
    for m in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "+ ", "> "] {
        if t.starts_with(m) {
            return m.len();
        }
    }
    let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if d > 0 && (t[d..].starts_with(". ") || t[d..].starts_with(") ")) {
        return d + 2;
    }
    0
}

pub enum Mark {
    Bullet,
    Number,
    Task,
    Quote,
    Heading(usize),
}

pub fn toggle_mark(b: &mut Buffer, m: Mark) {
    let (a, z) = line_span(b);
    let has = |l: &str| {
        let t = l.trim_start();
        match m {
            Mark::Bullet => (t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ")) && !t[2..].starts_with('['),
            Mark::Task => t.starts_with("- ["),
            Mark::Number => t.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) && marker(t) > 0,
            Mark::Quote => t.starts_with("> "),
            Mark::Heading(n) => n > 0 && t.starts_with(&format!("{} ", "#".repeat(n))),
        }
    };
    let all = (a..=z).all(|i| b.lines[i].trim().is_empty() || has(&b.lines[i])) && (a..=z).any(|i| has(&b.lines[i]));
    let many = z > a;
    map_lines(b, |i, l| {
        if l.trim().is_empty() && many {
            return l.to_string();
        }
        let k = indent_of(l);
        let t = &l[k..];
        // kutipan ditambahkan di depan penanda lain
        let body = if matches!(m, Mark::Quote) {
            t.strip_prefix("> ").unwrap_or(t)
        } else {
            &t[marker(t)..]
        };
        if all {
            return format!("{}{body}", &l[..k]);
        }
        let p = match m {
            Mark::Bullet => "- ".into(),
            Mark::Task => "- [ ] ".into(),
            Mark::Number => format!("{}. ", i + 1),
            Mark::Quote => "> ".into(),
            Mark::Heading(0) => String::new(),
            Mark::Heading(n) => "#".repeat(n) + " ",
        };
        format!("{}{p}{body}", &l[..k])
    });
}

pub fn indent(b: &mut Buffer) {
    let (a, z) = line_span(b);
    if a == z && marker(b.lines[a].trim_start()) == 0 && b.sel.range().0.line == b.sel.range().1.line {
        let n = 4 - b.sel.range().0.col % 4;
        b.insert(&" ".repeat(n), false);
    } else {
        map_lines(b, |_, l| if l.is_empty() { String::new() } else { format!("    {l}") });
    }
}
pub fn outdent(b: &mut Buffer) {
    map_lines(b, |_, l| {
        if let Some(r) = l.strip_prefix('\t') {
            return r.to_string();
        }
        l[l.chars().take(4).take_while(|c| *c == ' ').count()..].to_string()
    });
}

/// Enter pintar: lanjutkan daftar/kutipan, kosongkan butir hampa.
pub fn newline(b: &mut Buffer) {
    let p = b.sel.range().0;
    let l = b.lines[p.line].clone();
    let k = indent_of(&l);
    let t = &l[k..];
    let m = marker(t);
    let heading = t.starts_with('#');
    if b.sel.is_empty() && m > 0 && !heading && p.col >= k + m {
        if t[m..].trim().is_empty() {
            let e = Pos::new(p.line, l.len());
            b.begin();
            let e = b.replace(Pos::new(p.line, 0), e, "");
            b.sel = Sel::at(e);
            b.commit(false);
            return;
        }
        let mk = &t[..m];
        let next = if mk.starts_with("- [") {
            "- [ ] ".to_string()
        } else if let Ok(n) = mk.trim_end().trim_end_matches(['.', ')']).parse::<u64>() {
            format!("{}{} ", n + 1, &mk.trim_end()[mk.trim_end().len() - 1..])
        } else {
            mk.to_string()
        };
        b.insert(&format!("\n{}{next}", &l[..k]), true);
    } else {
        let ind = &l[..k.min(p.col)];
        b.insert(&format!("\n{ind}"), true);
    }
}

pub fn duplicate(b: &mut Buffer) {
    if b.sel.is_empty() {
        let p = b.sel.cur;
        let l = b.lines[p.line].clone();
        b.begin();
        let e = Pos::new(p.line, l.len());
        b.replace(e, e, &format!("\n{l}"));
        b.sel = Sel::at(Pos::new(p.line + 1, p.col));
        b.commit(false);
    } else {
        let t = b.selected();
        let e = b.sel.range().1;
        b.begin();
        let z = b.replace(e, e, &t);
        b.sel = Sel { anchor: e, cur: z };
        b.commit(false);
    }
}

pub fn delete_line(b: &mut Buffer) {
    let (a, z) = line_span(b);
    let col = b.sel.cur.col;
    b.begin();
    if z + 1 < b.lines.len() {
        b.replace(Pos::new(a, 0), Pos::new(z + 1, 0), "");
    } else if a > 0 {
        let s = Pos::new(a - 1, b.lines[a - 1].len());
        let e = b.end();
        b.replace(s, e, "");
    } else {
        let e = b.end();
        b.replace(Pos::default(), e, "");
    }
    b.sel = Sel::at(b.clamp(Pos::new(a, col)));
    b.commit(false);
}

pub fn move_lines(b: &mut Buffer, up: bool) {
    let (a, z) = line_span(b);
    if up && a == 0 || !up && z + 1 >= b.lines.len() {
        return;
    }
    let sel = b.sel;
    let (s, e) = if up { (a - 1, z) } else { (a, z + 1) };
    let mut v: Vec<String> = b.lines[s..=e].to_vec();
    if up {
        v.rotate_left(1);
    } else {
        v.rotate_right(1);
    }
    b.begin();
    let end = Pos::new(e, b.lines[e].len());
    b.replace(Pos::new(s, 0), end, &v.join("\n"));
    let sh = |p: Pos| Pos::new(if up { p.line - 1 } else { p.line + 1 }, p.col);
    b.sel = Sel { anchor: b.clamp(sh(sel.anchor)), cur: b.clamp(sh(sel.cur)) };
    b.commit(false);
}

/// Sisipkan blok dengan baris kosong di sekelilingnya. `$` pertama = posisi kursor.
pub fn insert_block(b: &mut Buffer, text: &str) {
    let p = b.sel.range().0;
    let l = &b.lines[p.line];
    let mut s = String::new();
    if !l[..p.col].trim().is_empty() {
        s += "\n\n";
    } else if p.line > 0 && !b.lines[p.line - 1].trim().is_empty() {
        s += "\n";
    }
    let pre = s.len();
    s += text;
    let e = b.sel.range().1;
    if !b.lines[e.line][e.col..].trim().is_empty() {
        s += "\n\n";
    } else if e.line + 1 < b.lines.len() && !b.lines[e.line + 1].trim().is_empty() {
        s += "\n";
    }
    let cur = text.find('\u{1}').map(|i| pre + i);
    let s2 = s.replace('\u{1}', "");
    let start = b.byte_offset(p);
    b.begin();
    let z = b.replace(p, e, &s2);
    b.sel = Sel::at(match cur {
        Some(c) => b.pos_of(start + c),
        None => z,
    });
    b.commit(false);
}

pub fn table(rows: usize, cols: usize) -> String {
    let mut s = format!("|{}\n|{}\n", (1..=cols).map(|i| format!(" Kolom {i} |")).collect::<String>(), " --- |".repeat(cols));
    for _ in 0..rows {
        s += &format!("|{}\n", "  |".repeat(cols));
    }
    s.trim_end().to_string()
}

/// Rapikan tabel pipa di sekitar kursor. false bila kursor tidak di dalam tabel.
pub fn format_table(b: &mut Buffer) -> bool {
    let line = b.sel.cur.line;
    let is = |l: &str| l.trim_start().starts_with('|') || l.contains(" | ");
    if !is(&b.lines[line]) {
        return false;
    }
    let mut a = line;
    while a > 0 && is(&b.lines[a - 1]) {
        a -= 1;
    }
    let mut z = line;
    while z + 1 < b.lines.len() && is(&b.lines[z + 1]) {
        z += 1;
    }
    let split = |l: &str| -> Vec<String> {
        let t = l.trim();
        let t = t.strip_prefix('|').unwrap_or(t);
        let t = if t.ends_with('|') && !t.ends_with("\\|") { &t[..t.len() - 1] } else { t };
        let mut v = vec![String::new()];
        let mut esc = false;
        let mut tick = false;
        for c in t.chars() {
            if c == '`' {
                tick = !tick;
            }
            if c == '|' && !esc && !tick {
                v.push(String::new());
            } else {
                v.last_mut().unwrap().push(c);
            }
            esc = c == '\\' && !esc;
        }
        v.iter().map(|s| s.trim().to_string()).collect()
    };
    let grid: Vec<Vec<String>> = (a..=z).map(|i| split(&b.lines[i])).collect();
    let sep = |r: &Vec<String>| r.iter().all(|c| !c.is_empty() && c.chars().all(|k| matches!(k, '-' | ':')) && c.contains('-'));
    if grid.len() < 2 || !sep(&grid[1]) {
        return false;
    }
    let n = grid.iter().map(|r| r.len()).max().unwrap();
    let w = |s: &str| s.chars().map(crate::buffer::cw).sum::<usize>();
    let get = |r: usize, c: usize| grid[r].get(c).map(|s| s.as_str()).unwrap_or("");
    let widths: Vec<usize> = (0..n).map(|c| (0..grid.len()).filter(|r| *r != 1).map(|r| w(get(r, c))).max().unwrap_or(0).max(3)).collect();
    let mut out = Vec::new();
    for r in 0..grid.len() {
        let mut s = String::from("|");
        for (c, &wd) in widths.iter().enumerate() {
            let al = get(1, c);
            let (left, right) = (al.starts_with(':'), al.ends_with(':') && al.len() > 1);
            if r == 1 {
                s += &format!(" {}{}{} |", if left { ":" } else { "-" }, "-".repeat(wd - 2), if right { ":" } else { "-" });
            } else {
                let t = get(r, c);
                let pad = wd - w(t);
                let (pl, pr) = match (left, right) {
                    (true, true) => (pad / 2, pad - pad / 2),
                    (false, true) => (pad, 0),
                    _ => (0, pad),
                };
                s += &format!(" {}{t}{} |", " ".repeat(pl), " ".repeat(pr));
            }
        }
        out.push(s);
    }
    let keep = b.sel.cur;
    b.begin();
    let e = Pos::new(z, b.lines[z].len());
    b.replace(Pos::new(a, 0), e, &out.join("\n"));
    b.sel = Sel::at(b.clamp(keep));
    b.commit(false);
    true
}

/// Pindah ke sel tabel berikut/sebelumnya; baris baru ditambahkan di akhir.
pub fn next_cell(b: &mut Buffer, back: bool) -> bool {
    let p = b.sel.cur;
    if b.sel.anchor.line != p.line || !b.lines[p.line].trim_start().starts_with('|') {
        return false;
    }
    format_table(b);
    let cells = |l: &str| -> Vec<(usize, usize)> {
        let bars: Vec<usize> = l.char_indices().filter(|(i, c)| *c == '|' && (*i == 0 || l.as_bytes()[i - 1] != b'\\')).map(|x| x.0).collect();
        bars.windows(2).map(|w| (w[0] + 1, w[1])).collect()
    };
    let is_sep = |l: &str| l.contains("---") && l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
    let p = b.sel.cur;
    let cs = cells(&b.lines[p.line]);
    let Some(i) = cs.iter().position(|c| p.col >= c.0 && p.col <= c.1).or(if cs.is_empty() { None } else { Some(0) }) else { return false };
    let mut line = p.line;
    let mut idx = i as isize + if back { -1 } else { 1 };
    if idx < 0 || idx as usize >= cs.len() {
        loop {
            if back {
                if line == 0 || !b.lines[line - 1].trim_start().starts_with('|') {
                    return true;
                }
                line -= 1;
            } else {
                if line + 1 >= b.lines.len() || !b.lines[line + 1].trim_start().starts_with('|') {
                    let e = Pos::new(line, b.lines[line].len());
                    b.begin();
                    b.replace(e, e, &format!("\n|{}", "     |".repeat(cs.len())));
                    b.commit(false);
                }
                line += 1;
            }
            if !is_sep(&b.lines[line]) {
                break;
            }
        }
        let n = cells(&b.lines[line]).len() as isize;
        idx = if back { n - 1 } else { 0 };
    }
    if let Some(c) = cells(&b.lines[line]).get(idx.max(0) as usize) {
        let t = &b.lines[line][c.0..c.1];
        let (a, z) = if t.trim().is_empty() { (c.0 + 1, c.0 + 1) } else { (c.0 + t.len() - t.trim_start().len(), c.0 + t.trim_end().len()) };
        b.sel = Sel { anchor: Pos::new(line, a), cur: Pos::new(line, z) };
        b.sel = Sel { anchor: b.clamp(b.sel.anchor), cur: b.clamp(b.sel.cur) };
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn b(t: &str, a: (usize, usize), c: (usize, usize)) -> Buffer {
        let mut x = Buffer::new(t);
        x.sel = Sel { anchor: Pos::new(a.0, a.1), cur: Pos::new(c.0, c.1) };
        x
    }
    #[test]
    fn wrap_toggle() {
        let mut x = b("halo dunia", (0, 0), (0, 4));
        toggle_wrap(&mut x, "**", "**");
        assert_eq!(x.text(), "**halo** dunia");
        toggle_wrap(&mut x, "*", "*");
        assert_eq!(x.text(), "***halo*** dunia");
        toggle_wrap(&mut x, "*", "*");
        assert_eq!(x.text(), "**halo** dunia");
        toggle_wrap(&mut x, "**", "**");
        assert_eq!(x.text(), "halo dunia");
    }
    #[test]
    fn marks() {
        let mut x = b("a\nb", (0, 0), (1, 1));
        toggle_mark(&mut x, Mark::Number);
        assert_eq!(x.text(), "1. a\n2. b");
        toggle_mark(&mut x, Mark::Bullet);
        assert_eq!(x.text(), "- a\n- b");
        toggle_mark(&mut x, Mark::Bullet);
        assert_eq!(x.text(), "a\nb");
        x.undo();
        assert_eq!(x.text(), "- a\n- b");
        let mut x = b("# judul", (0, 7), (0, 7));
        toggle_mark(&mut x, Mark::Heading(3));
        assert_eq!((x.text().as_str(), x.sel.cur.col), ("### judul", 9));
    }
    #[test]
    fn enter() {
        let mut x = b("9. satu", (0, 7), (0, 7));
        newline(&mut x);
        assert_eq!(x.text(), "9. satu\n10. ");
        newline(&mut x);
        assert_eq!(x.text(), "9. satu\n");
        let mut x = b("  - [x] s", (0, 9), (0, 9));
        newline(&mut x);
        assert_eq!(x.text(), "  - [x] s\n  - [ ] ");
    }
    #[test]
    fn lines() {
        let mut x = b("a\nb\nc", (1, 0), (1, 0));
        move_lines(&mut x, true);
        assert_eq!(x.text(), "b\na\nc");
        move_lines(&mut x, false);
        move_lines(&mut x, false);
        assert_eq!(x.text(), "a\nc\nb");
        delete_line(&mut x);
        assert_eq!(x.text(), "a\nc");
        duplicate(&mut x);
        assert_eq!(x.text(), "a\nc\nc");
        let mut x = b("teks\nlain", (0, 4), (0, 4));
        insert_block(&mut x, "```\n\u{1}\n```");
        assert_eq!(x.text(), "teks\n\n```\n\n```\n\nlain".replace("```\n\nlain", "```\n\nlain"));
        assert_eq!(x.sel.cur, Pos::new(3, 0));
    }
    #[test]
    fn tables() {
        let mut x = b("|a|bb|\n|-|:-:|\n|xxxx|y|", (0, 1), (0, 1));
        assert!(format_table(&mut x));
        assert_eq!(x.text(), "| a    | bb  |\n| ---- | :-: |\n| xxxx |  y  |");
        x.sel = Sel::at(Pos::new(0, 9));
        assert!(next_cell(&mut x, false));
        assert_eq!(x.sel.cur.line, 2);
        assert_eq!(x.selected(), "xxxx");
        next_cell(&mut x, false);
        next_cell(&mut x, false);
        assert_eq!(x.lines.len(), 4);
    }
}
