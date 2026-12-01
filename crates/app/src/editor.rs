//! Widget editor monospasi tervirtualisasi: hanya baris terlihat yang digambar.
use crate::buffer::{cw, wrap_line, Buffer, Pos, Sel, TAB};
use crate::{hl, ops, theme};
use eframe::egui::{self, text::CCursor, text::LayoutJob, vec2, Color32, Event, Galley, Key, Pos2, Rect, Sense, Stroke, TextFormat};
use std::{ops::Range, sync::Arc};

pub struct Opts {
    pub size: f32,
    pub wrap: bool,
    pub numbers: bool,
    pub whitespace: bool,
    pub markdown: bool,
    pub lang: Option<&'static crate::lang::Lang>,
    pub guides: bool,
    pub dark: bool,
    pub read_only: bool,
}

#[derive(Default)]
pub struct Out {
    pub changed: bool,
    pub paste_image: Option<Arc<egui::ColorImage>>,
    pub focused: bool,
}

#[derive(Default)]
pub struct Editor {
    pub scroll: egui::Vec2,
    /// gulir agar kursor terlihat pada bingkai berikut
    pub reveal: bool,
    /// taruh baris kursor di tengah
    pub center: bool,
    pub want_focus: bool,
    goal: Option<usize>,
    states: (u64, &'static str, Vec<u8>),
    maxcol: (u64, usize),
    preedit: String,
    drag: Option<(Pos, Pos)>,
    drag_mode: u8,
    blink: f64,
    page: usize,
    bar_drag: Option<f32>,
    pub hits: Vec<(Pos, Pos)>,
    /// pelengkap kata: (awal kata, pilihan, indeks)
    pub comp: Option<(Pos, Vec<String>, usize)>,
    col_from: Option<(usize, usize)>,
    col_to: Option<(usize, usize)>,
    /// baris visual paling atas yang terlihat -> baris logis (pecahan)
    pub top_line: f32,
    pub row_h: f32,
}

struct RowGalley {
    galley: Arc<Galley>,
    /// (byte baris, indeks karakter tampilan)
    map: Vec<(usize, usize)>,
    x0: f32,
}
impl RowGalley {
    fn x(&self, byte: usize) -> f32 {
        let i = match self.map.binary_search_by_key(&byte, |m| m.0) {
            Ok(i) => i,
            Err(i) => i.min(self.map.len() - 1),
        };
        self.x0 + self.galley.pos_from_cursor(CCursor::new(self.map[i].1)).min.x
    }
    fn byte(&self, x: f32) -> usize {
        let c = self.galley.cursor_from_pos(vec2(x - self.x0, 1.0)).index.0;
        let i = self.map.partition_point(|m| m.1 < c);
        // di tengah tab: pilih sisi terdekat
        if i > 0 && i < self.map.len() && self.map[i].1 != c && c - self.map[i - 1].1 < self.map[i].1 - c {
            return self.map[i - 1].0;
        }
        self.map[i.min(self.map.len() - 1)].0
    }
}

/// Kolom visual relatif awal baris visual.
fn vcol(l: &str, a: usize, byte: usize) -> usize {
    let mut x = 0;
    for c in l[a..byte].chars() {
        x += if c == '\t' { TAB - x % TAB } else { cw(c) };
    }
    x
}
fn byte_at(l: &str, r: Range<usize>, col: usize) -> usize {
    let mut x = 0;
    for (i, c) in l[r.clone()].char_indices() {
        let w = if c == '\t' { TAB - x % TAB } else { cw(c) };
        if x + w > col {
            return r.start + i;
        }
        x += w;
    }
    r.end
}

/// Seleksi kotak dari (baris, kolom visual) ke (baris, kolom visual).
pub fn column_select(b: &mut Buffer, from: (usize, usize), to: (usize, usize)) {
    let (l0, l1) = (from.0.min(to.0), from.0.max(to.0).min(b.lines.len() - 1));
    let mut v: Vec<Sel> = Vec::new();
    for line in l0..=l1 {
        let l = &b.lines[line];
        let at = |c: usize| Pos::new(line, byte_at(l, 0..l.len(), c));
        let s = Sel { anchor: at(from.1), cur: at(to.1) };
        // baris yang lebih pendek dari kotak dilewati kecuali kotaknya tanpa lebar
        if from.1 != to.1 && s.is_empty() && vcol(l, 0, l.len()) <= from.1.min(to.1) && l1 > l0 && line != to.0 {
            continue;
        }
        v.push(s);
    }
    if to.0 < from.0 {
        v.reverse();
    }
    if let Some(l) = v.pop() {
        b.sel = l;
    }
    b.multi = v;
}

/// (indeks sub-baris, rentang byte) untuk posisi.
fn sub_of(l: &str, wrap: usize, col: usize) -> (usize, Range<usize>) {
    let w = wrap_line(l, wrap);
    let i = w.partition_point(|s| *s <= col).saturating_sub(1);
    (i, w[i]..w.get(i + 1).copied().unwrap_or(l.len()))
}

impl Editor {
    pub fn focused() -> Editor {
        Editor { want_focus: true, ..Default::default() }
    }
    pub fn goto(&mut self, b: &mut Buffer, p: Pos) {
        b.sel = Sel::at(b.clamp(p));
        self.reveal = true;
        self.center = true;
        self.want_focus = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&self, ui: &egui::Ui, l: &str, r: Range<usize>, spans: &[(usize, usize, hl::St)], o: &Opts, p: &theme::Pal, cell: f32, view_w: f32) -> RowGalley {
        let fid = theme::mono(o.size);
        // baris sangat panjang tanpa lipat: tata hanya bagian yang terlihat
        let (mut skip, mut take) = (0usize, usize::MAX);
        if r.len() > 1500 {
            skip = ((self.scroll.x / cell) as usize).saturating_sub(16);
            take = (view_w / cell) as usize + 48;
        }
        let mut job = LayoutJob { wrap: egui::text::TextWrapping::no_max_width(), break_on_newline: false, ..Default::default() };
        let mut map = Vec::new();
        let mut x = 0usize;
        let mut disp = 0usize;
        let mut started = skip == 0;
        let mut x0 = 0.0;
        let mut si = spans.partition_point(|s| s.1 <= r.start);
        let mut text = String::new();
        let fmt = |s: Option<&(usize, usize, hl::St)>| {
            let st = s.map(|s| s.2).unwrap_or(hl::St { color: p.fg, bold: false, strike: false, bg: false });
            let mut f = TextFormat::simple(fid.clone(), st.color);
            if st.bold {
                f.font_id.family = theme::mono_bold();
            }
            if st.strike {
                f.strikethrough = Stroke::new(1.0, st.color);
            }
            if st.bg {
                f.background = p.code_bg;
            }
            f
        };
        let mut last = r.end;
        for (i, c) in l[r.clone()].char_indices() {
            let at = r.start + i;
            let w = if c == '\t' { TAB - x % TAB } else { cw(c) };
            if !started {
                if x < skip {
                    x += w;
                    continue;
                }
                started = true;
                x0 = x as f32 * cell;
            }
            if x >= skip.saturating_add(take) {
                last = at;
                break;
            }
            while si < spans.len() && spans[si].1 <= at {
                if !text.is_empty() {
                    job.append(&text, 0.0, fmt(spans.get(si)));
                    text.clear();
                }
                si += 1;
            }
            map.push((at, disp));
            match c {
                '\t' => {
                    text.extend(std::iter::repeat_n(if o.whitespace { '·' } else { ' ' }, w));
                    disp += w;
                }
                ' ' if o.whitespace => {
                    text.push('·');
                    disp += 1;
                }
                c if c.is_control() => {
                    text.push('¤');
                    disp += 1;
                }
                c => {
                    text.push(c);
                    disp += 1;
                }
            }
            x += w;
        }
        if !text.is_empty() || job.is_empty() {
            job.append(&text, 0.0, fmt(spans.get(si)));
        }
        map.push((last, disp));
        RowGalley { galley: ui.painter().layout_job(job), map, x0 }
    }

    fn restate(&mut self, b: &Buffer, o: &Opts) {
        let key = if o.markdown { "md" } else { o.lang.map(|l| l.id).unwrap_or("") };
        if self.states.0 != b.rev || self.states.1 != key || self.states.2.len() != b.lines.len() {
            let v = match o.lang {
                _ if o.markdown => hl::states(&b.lines, true),
                Some(l) => crate::lang::states(&b.lines, l),
                None => vec![0; b.lines.len()],
            };
            self.states = (b.rev, key, v);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, b: &mut Buffer, o: &Opts) -> Out {
        let mut out = Out::default();
        let p = theme::pal(o.dark);
        let rect = ui.available_rect_before_wrap();
        let id = ui.scope_id().with("ed");
        let fid = theme::mono(o.size);
        let (cell, rh) = ui.ctx().fonts_mut(|f| (f.glyph_width(&fid, '0'), (f.row_height(&fid) * 1.08).ceil()));
        self.row_h = rh;
        let gutter = if o.numbers { (b.lines.len().to_string().len().max(3) as f32 + 1.5) * cell } else { 6.0 };
        use crate::ui::BAR;
        let body = Rect::from_min_max(Pos2::new(rect.left() + gutter, rect.top()), Pos2::new(rect.right() - BAR, rect.bottom()));
        let wrap = if o.wrap { (((body.width() - 6.0) / cell) as usize).max(10) } else { 0 };
        b.set_wrap(wrap);

        let resp = ui.interact(rect, id, Sense::click_and_drag());
        if self.want_focus {
            self.want_focus = false;
            ui.memory_mut(|m| m.request_focus(id));
        }
        let on_bar = ui.input(|i| i.pointer.interact_pos()).map(|q| q.x > rect.right() - BAR).unwrap_or(false);
        if (resp.clicked() || resp.drag_started()) && !on_bar {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let focus = ui.memory(|m| m.has_focus(id));
        out.focused = focus;
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, p.bg);

        self.restate(b, o);

        // ---- papan ketik
        if focus {
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false }));
            let rev = b.rev;
            let sel = b.sel;
            self.keys(ui, b, o, &mut out);
            if b.rev != rev {
                out.changed = true;
            }
            if b.sel != sel || b.rev != rev {
                self.reveal = true;
                self.blink = ui.input(|i| i.time);
            }
        }
        self.restate(b, o);

        // ---- gulir
        let total = b.total_rows();
        let view_h = rect.height();
        self.page = ((view_h / rh) as usize).saturating_sub(1).max(1);
        let content_h = total as f32 * rh + view_h * 0.35;
        if wrap == 0 && self.maxcol.0 != b.rev {
            self.maxcol = (b.rev, b.lines.iter().map(|l| if l.len() < 4000 { vcol(l, 0, l.len()) } else { l.len() }).max().unwrap_or(0));
        }
        let content_w = if wrap == 0 { (self.maxcol.1 + 8) as f32 * cell } else { 0.0 };
        if ui.rect_contains_pointer(rect) {
            let d = ui.input(|i| if i.modifiers.command { egui::Vec2::ZERO } else { i.smooth_scroll_delta() });
            let d = if ui.input(|i| i.modifiers.shift) && d.x == 0.0 { vec2(d.y, 0.0) } else { d };
            self.scroll -= d;
        }
        // kursor terlihat
        if self.reveal {
            let c = b.clamp(b.sel.cur);
            b.sel.cur = c;
            b.sel.anchor = b.clamp(b.sel.anchor);
            let (s, r) = sub_of(&b.lines[c.line], wrap, c.col);
            let row = b.row_of_line(c.line) + s;
            let y = row as f32 * rh;
            if self.center && (y < self.scroll.y || y + rh > self.scroll.y + view_h) {
                self.scroll.y = y - view_h / 3.0;
            }
            if y < self.scroll.y {
                self.scroll.y = y;
            } else if y + rh > self.scroll.y + view_h - 8.0 {
                self.scroll.y = y + rh - view_h + 8.0;
            }
            if wrap == 0 {
                let x = vcol(&b.lines[c.line], r.start, c.col) as f32 * cell;
                if x < self.scroll.x + 2.0 * cell {
                    self.scroll.x = x - 6.0 * cell;
                } else if x > self.scroll.x + body.width() - 4.0 * cell {
                    self.scroll.x = x - body.width() + 10.0 * cell;
                }
            }
            self.reveal = false;
            self.center = false;
        }
        self.scroll.y = self.scroll.y.clamp(0.0, (content_h - view_h).max(0.0));
        self.scroll.x = self.scroll.x.clamp(0.0, (content_w - body.width()).max(0.0));

        // ---- baris terlihat
        const PAD: f32 = 4.0;
        let first = ((self.scroll.y - PAD).max(0.0) / rh) as usize;
        let n = (view_h / rh).ceil() as usize + 1;
        let (l0, s0) = b.line_of_row(first);
        self.top_line = l0 as f32 + s0 as f32 / wrap_line(&b.lines[l0], wrap).len() as f32;
        let ox = body.left() + 3.0 - self.scroll.x;
        let y_of = |row: usize| rect.top() + PAD + row as f32 * rh - self.scroll.y;
        struct Vis {
            line: usize,
            r: Range<usize>,
            last: bool,
            y: f32,
            g: RowGalley,
        }
        let mut vis: Vec<Vis> = Vec::with_capacity(n);
        let mut row = first;
        let mut line = l0;
        'o: while line < b.lines.len() {
            let l = &b.lines[line];
            let w = wrap_line(l, wrap);
            let long = l.len() > 20_000;
            let spans = if o.markdown && !long { hl::markdown(l, self.states.2[line], p) } else if let (Some(g), false) = (o.lang, long) { hl::code_line(l, g, self.states.2[line], p) } else { vec![(0, l.len(), hl::St { color: p.fg, bold: false, strike: false, bg: false })] };
            for (k, a) in w.iter().enumerate() {
                if line == l0 && k < s0 {
                    continue;
                }
                let e = w.get(k + 1).copied().unwrap_or(l.len());
                let y = y_of(row);
                if y > rect.bottom() {
                    break 'o;
                }
                let g = self.row(ui, l, *a..e, &spans, o, p, cell, body.width());
                vis.push(Vis { line, r: *a..e, last: k + 1 == w.len(), y, g });
                row += 1;
            }
            line += 1;
        }

        // ---- tetikus
        let hit = |pt: Pos2| -> Pos {
            let Some(v) = vis.iter().rev().find(|v| pt.y >= v.y).or(vis.first()) else { return Pos::default() };
            let mut by = v.g.byte(pt.x - ox);
            // ujung baris lipat milik baris berikutnya
            if !v.last && by >= v.r.end {
                by = b.left(Pos::new(v.line, v.r.end)).col.max(v.r.start);
            }
            Pos::new(v.line, by.min(b.lines[v.line].len()))
        };
        let ptr = ui.input(|i| i.pointer.interact_pos());
        let at = ptr.map(hit).unwrap_or_default();
        let over_bar = ptr.map(|q| q.x > rect.right() - BAR).unwrap_or(false);
        if self.bar_drag.is_none() && !over_bar || self.drag.is_some() {
            if let Some(q) = ptr {
                let in_gutter = q.x < body.left() && o.numbers;
                let pressed = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
                if pressed {
                    let pos = at;
                    if in_gutter {
                        let e = if pos.line + 1 < b.lines.len() { Pos::new(pos.line + 1, 0) } else { b.end() };
                        let a = Pos::new(pos.line, 0);
                        b.sel = Sel { anchor: a, cur: e };
                        self.drag = Some((a, e));
                        self.drag_mode = 2;
                    } else if ui.input(|i| i.modifiers.alt) {
                        let l = &b.lines[pos.line];
                        self.col_from = Some((pos.line, vcol(l, 0, pos.col)));
                        b.multi.clear();
                        b.sel = Sel::at(pos);
                        self.drag = Some((pos, pos));
                        self.drag_mode = 3;
                    } else if ui.input(|i| i.modifiers.command) {
                        // tambah kursor
                        let old = b.sel;
                        b.multi.push(old);
                        b.sel = Sel::at(pos);
                        self.drag = Some((pos, pos));
                        self.drag_mode = 0;
                    } else if ui.input(|i| i.modifiers.shift) {
                        b.multi.clear();
                        b.sel.cur = pos;
                        self.drag = Some((b.sel.anchor, b.sel.anchor));
                        self.drag_mode = 0;
                    } else {
                        b.multi.clear();
                        b.sel = Sel::at(pos);
                        self.drag = Some((pos, pos));
                        self.drag_mode = 0;
                    }
                    self.comp = None;
                    self.goal = None;
                    self.blink = ui.input(|i| i.time);
                }
                if resp.triple_clicked() && !in_gutter {
                    let l = at.line;
                    let e = if l + 1 < b.lines.len() { Pos::new(l + 1, 0) } else { b.end() };
                    b.sel = Sel { anchor: Pos::new(l, 0), cur: e };
                } else if resp.double_clicked() && !in_gutter {
                    let (a, e) = b.word_at(at);
                    b.sel = Sel { anchor: a, cur: e };
                } else if let (Some((a, e)), true) = (self.drag, resp.dragged_by(egui::PointerButton::Primary)) {
                    let pos = at;
                    if let (3, Some(from)) = (self.drag_mode, self.col_from) {
                        let to = (pos.line, ((q.x - ox) / cell).max(0.0).round() as usize);
                        column_select(b, from, to);
                    } else if self.drag_mode == 2 {
                        b.sel = if pos.line >= a.line { Sel { anchor: a, cur: if pos.line + 1 < b.lines.len() { Pos::new(pos.line + 1, 0) } else { b.end() } } } else { Sel { anchor: e, cur: Pos::new(pos.line, 0) } };
                    } else {
                        b.sel.cur = pos;
                    }
                    // gulir otomatis saat menyeret keluar
                    let dy = if q.y < rect.top() { q.y - rect.top() } else if q.y > rect.bottom() { q.y - rect.bottom() } else { 0.0 };
                    if dy != 0.0 {
                        self.scroll.y += dy.clamp(-40.0, 40.0) * 0.6;
                        ui.ctx().request_repaint();
                    }
                }
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }
        if resp.hovered() && !over_bar {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        // klik kanan di luar seleksi memindahkan kursor
        if resp.secondary_clicked() {
            if ptr.is_some() {
                let pos = at;
                let (a, e) = b.sel.range();
                if pos < a || pos > e {
                    b.sel = Sel::at(pos);
                }
            }
        }

        // ---- gambar
        let (sa, se) = b.sel.range();
        // kata yang sama dengan seleksi ikut ditandai
        let same: Vec<String> = if !b.sel.is_empty() && sa.line == se.line {
            let t = b.selected();
            if t.len() > 1 && t.len() < 80 && !t.trim().is_empty() && t.chars().all(|c| c.is_alphanumeric() || c == '_') { vec![t] } else { vec![] }
        } else {
            vec![]
        };
        let pair = if b.sel.is_empty() && focus { ops::brace(b) } else { None };

        let tp = painter.with_clip_rect(Rect::from_min_max(Pos2::new(body.left(), rect.top()), body.max));
        for v in &vis {
            let rr = Rect::from_min_size(Pos2::new(body.left(), v.y), vec2(body.width(), rh));
            if b.sel.is_empty() && v.line == b.sel.cur.line {
                tp.rect_filled(rr, 0.0, p.line_hl);
            }
            // hasil cari
            let i = self.hits.partition_point(|h| h.1 < Pos::new(v.line, v.r.start));
            for h in self.hits[i..].iter().take_while(|h| h.0 < Pos::new(v.line, v.r.end + 1)) {
                self.mark(&tp, b, v.line, &v.r, v.last, &v.g, h.0, h.1, ox, v.y, rh, cell, p.find);
            }
            if o.guides {
                let l = &b.lines[v.line];
                let ind = vcol(l, 0, ops::indent_of(l));
                for k in (TAB..ind).step_by(TAB) {
                    tp.vline(ox + k as f32 * cell, v.y..=v.y + rh, Stroke::new(1.0, p.border.gamma_multiply(0.7)));
                }
            }
            for w in &same {
                let l = &b.lines[v.line][v.r.clone()];
                for (i, _) in l.match_indices(w.as_str()) {
                    let a = Pos::new(v.line, v.r.start + i);
                    let z = Pos::new(v.line, a.col + w.len());
                    if (a, z) != (sa, se) {
                        self.mark(&tp, b, v.line, &v.r, v.last, &v.g, a, z, ox, v.y, rh, cell, p.tip.gamma_multiply(0.22));
                    }
                }
            }
            for m in b.multi.iter().filter(|m| !m.is_empty()) {
                let (x, y) = m.range();
                self.mark(&tp, b, v.line, &v.r, v.last, &v.g, x, y, ox, v.y, rh, cell, p.sel);
            }
            if !b.sel.is_empty() {
                self.mark(&tp, b, v.line, &v.r, v.last, &v.g, sa, se, ox, v.y, rh, cell, p.sel);
            }
            if let Some((x, y)) = pair {
                for q in [x, y] {
                    if q.line == v.line && q.col >= v.r.start && q.col < v.r.end {
                        let z = Pos::new(q.line, q.col + 1);
                        self.mark(&tp, b, v.line, &v.r, v.last, &v.g, q, z, ox, v.y, rh, cell, p.find.gamma_multiply(0.8));
                    }
                }
            }
            tp.galley(Pos2::new(ox + v.g.x0, v.y), v.g.galley.clone(), p.fg);
            if v.r.start == 0 && b.marks.contains(&v.line) {
                painter.circle_filled(Pos2::new(rect.left() + 6.0, v.y + rh / 2.0), 4.5, p.link);
            }
            if o.numbers && v.r.start == 0 {
                let cur = v.line == b.sel.cur.line;
                painter.text(Pos2::new(body.left() - cell, v.y), egui::Align2::RIGHT_TOP, v.line + 1, theme::mono(o.size * 0.92), if cur { p.fg } else { p.muted });
            }
        }
        if o.numbers {
            painter.vline(body.left() - cell * 0.45, rect.y_range(), Stroke::new(1.0, p.border));
        }
        // kursor
        if focus {
            let c = b.sel.cur;
            if let Some(v) = vis.iter().find(|v| v.line == c.line && c.col >= v.r.start && (c.col < v.r.end || v.last && c.col <= v.r.end)) {
                let mut x = ox + v.g.x(c.col);
                if !self.preedit.is_empty() {
                    let g = tp.layout_no_wrap(self.preedit.clone(), fid.clone(), p.fg);
                    let pr = Rect::from_min_size(Pos2::new(x, v.y), g.size());
                    tp.rect_filled(pr, 0.0, p.code_bg);
                    tp.hline(pr.x_range(), v.y + rh - 1.0, Stroke::new(1.0, p.link));
                    x += g.size().x;
                    tp.galley(pr.min, g, p.fg);
                }
                let cr = Rect::from_min_size(Pos2::new(x, v.y), vec2(1.5, rh));
                let t = ui.input(|i| i.time) - self.blink;
                if t % 1.06 < 0.53 {
                    tp.rect_filled(cr, 0.0, p.fg);
                }
                if t % 1.06 < 0.53 {
                    for m in &b.multi {
                        if let Some(k) = vis.iter().find(|k| k.line == m.cur.line && m.cur.col >= k.r.start && (m.cur.col < k.r.end || k.last && m.cur.col <= k.r.end)) {
                            tp.rect_filled(Rect::from_min_size(Pos2::new(ox + k.g.x(m.cur.col), k.y), vec2(1.5, rh)), 0.0, p.fg);
                        }
                    }
                }
                self.comp_ui(ui, b, cr.left_bottom(), p);
                let wait = 0.53 - (t % 0.53);
                ui.ctx().request_repaint_after_secs(wait as f32 + 0.01);
                ui.output_mut(|o| {
                    o.ime = Some(egui::output::IMEOutput { purpose: Default::default(), rect, cursor_rect: cr, should_interrupt_composition: false });
                    o.mutable_text_under_cursor = true;
                });
            }
        }

        // ---- bilah gulir
        let track = Rect::from_min_max(Pos2::new(rect.right() - BAR, rect.top()), rect.max);
        let mut y = self.scroll.y;
        self.bar_drag = None;
        if crate::ui::vscroll(ui, track, id.with("vs"), p, &mut y, content_h, view_h, rh) {
            self.scroll.y = y;
            ui.ctx().request_repaint();
        }
        // tanda hasil cari pada lintasan
        for h in self.hits.iter().step_by((self.hits.len() / 400).max(1)) {
            let y = track.top() + BAR + h.0.line as f32 / b.lines.len().max(1) as f32 * (track.height() - 2.0 * BAR);
            painter.rect_filled(Rect::from_min_size(Pos2::new(track.left(), y), vec2(4.0, 2.0)), 0.0, p.warning);
        }
        if content_w > body.width() {
            let t = Rect::from_min_max(Pos2::new(body.left(), rect.bottom() - 8.0), Pos2::new(body.right(), rect.bottom()));
            let w = body.width() / content_w * t.width();
            let x = t.left() + self.scroll.x / content_w * t.width();
            painter.rect_filled(Rect::from_min_size(Pos2::new(x, t.top() + 2.0), vec2(w, 5.0)), 2.0, p.border);
        }
        ui.advance_cursor_after_rect(rect);
        out
    }

    /// Daftar pelengkap kata.
    fn comp_ui(&mut self, ui: &egui::Ui, b: &mut Buffer, at: Pos2, p: &theme::Pal) {
        let Some((start, list, sel)) = &self.comp else { return };
        let mut pick = None;
        egui::Area::new(ui.scope_id().with("comp")).order(egui::Order::Foreground).fixed_pos(at + vec2(0.0, 2.0)).constrain(true).show(ui.ctx(), |ui| {
            egui::Frame::new().fill(p.bg).stroke(Stroke::new(1.0, p.frame)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, w) in list.iter().enumerate() {
                    let (r, re) = ui.allocate_exact_size(vec2(220.0, 20.0), Sense::click());
                    if i == *sel || re.hovered() {
                        ui.painter().rect_filled(r, 0.0, p.menu_hl);
                    }
                    ui.painter().text(r.left_center() + vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, w, theme::mono(13.0), p.fg);
                    if re.is_pointer_button_down_on() {
                        pick = Some(w.clone());
                    }
                }
            });
        });
        if let Some(w) = pick {
            let s = *start;
            self.accept(b, s, &w);
        }
    }
    fn accept(&mut self, b: &mut Buffer, start: Pos, w: &str) {
        b.sel = Sel { anchor: start, cur: b.sel.cur };
        b.insert(w, false);
        self.comp = None;
    }

    #[allow(clippy::too_many_arguments)]
    fn mark(&self, tp: &egui::Painter, _b: &Buffer, line: usize, r: &Range<usize>, last: bool, g: &RowGalley, a: Pos, e: Pos, ox: f32, y: f32, rh: f32, cell: f32, color: Color32) {
        let (rs, re) = (Pos::new(line, r.start), Pos::new(line, r.end));
        if e <= rs || a > re || (a == re && !last) {
            return;
        }
        let x0 = if a <= rs { ox + g.x(r.start) } else { ox + g.x(a.col) };
        let x1 = if e > re { ox + g.x(r.end) + if last { cell * 0.6 } else { 0.0 } } else { ox + g.x(e.col) };
        if x1 > x0 {
            tp.rect_filled(Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + rh)), 0.0, color);
        }
    }

    fn keys(&mut self, ui: &egui::Ui, b: &mut Buffer, o: &Opts, out: &mut Out) {
        let events = ui.input(|i| i.events.clone());
        for ev in events {
            match ev {
                Event::Text(t) if !o.read_only && self.preedit.is_empty() => {
                    let cs = t.chars().next().unwrap_or(' ');
                    if cs.is_control() {
                        continue;
                    }
                    // bungkus seleksi
                    let pair = match t.as_str() {
                        "*" | "_" | "`" | "~" | "\"" => Some((t.as_str(), t.as_str())),
                        "(" => Some(("(", ")")),
                        "[" => Some(("[", "]")),
                        _ => None,
                    };
                    match pair {
                        _ if !b.multi.is_empty() => b.each(true, |_, s, _| (s.range().0, s.range().1, t.clone())),
                        Some((l, r)) if !b.sel.is_empty() && b.sel.range().0.line == b.sel.range().1.line => {
                            let (a, e) = b.sel.range();
                            let s = b.selected();
                            b.begin();
                            b.replace(a, e, &format!("{l}{s}{r}"));
                            b.sel = Sel { anchor: Pos::new(a.line, a.col + l.len()), cur: Pos::new(e.line, e.col + l.len()) };
                            b.commit(false);
                        }
                        _ => b.insert(&t, true),
                    }
                    self.goal = None;
                }
                Event::Ime(egui::ImeEvent::Preedit { text, .. }) => self.preedit = text,
                Event::Ime(egui::ImeEvent::Commit(t)) => {
                    self.preedit.clear();
                    if !o.read_only {
                        b.each(true, |_, s, _| (s.range().0, s.range().1, t.clone()));
                    }
                }
                Event::Copy | Event::Cut => {
                    if !b.multi.is_empty() {
                        let v: Vec<String> = b.sels().iter().map(|s| b.slice(s.range().0, s.range().1)).collect();
                        ui.ctx().copy_text(v.join("\n"));
                        if matches!(ev, Event::Cut) && !o.read_only {
                            b.each(false, |_, s, _| (s.range().0, s.range().1, String::new()));
                        }
                        continue;
                    }
                    let whole = b.sel.is_empty();
                    let t = if whole { b.lines[b.sel.cur.line].clone() + "\n" } else { b.selected() };
                    ui.ctx().copy_text(t);
                    if matches!(ev, Event::Cut) && !o.read_only {
                        if whole {
                            ops::delete_line(b);
                        } else {
                            b.insert("", false);
                        }
                    }
                }
                Event::Paste(t) if !o.read_only => {
                    let t = t.replace("\r\n", "\n").replace('\r', "\n");
                    if b.multi.is_empty() {
                        b.insert(&t, false);
                    } else {
                        // satu baris per kursor bila jumlahnya cocok
                        let parts: Vec<String> = t.trim_end_matches('\n').split('\n').map(String::from).collect();
                        let n = b.sels().len();
                        b.each(false, |_, s, i| (s.range().0, s.range().1, if parts.len() == n { parts[i].clone() } else { t.clone() }));
                    }
                }
                Event::PasteImage(i) if !o.read_only => out.paste_image = Some(i),
                Event::Key { key, pressed: true, modifiers: m, .. } => self.key(key, m, b, o),
                _ => {}
            }
        }
    }

    fn key(&mut self, key: Key, m: egui::Modifiers, b: &mut Buffer, o: &Opts) {
        let ctrl = m.command;
        let ro = o.read_only;
        // daftar pelengkap terbuka
        if let Some((start, list, i)) = self.comp.take() {
            match key {
                Key::ArrowDown => return self.comp = Some((start, list.clone(), (i + 1) % list.len())),
                Key::ArrowUp => return self.comp = Some((start, list.clone(), (i + list.len() - 1) % list.len())),
                Key::Enter | Key::Tab => return self.accept(b, start, &list[i]),
                Key::Escape => return,
                _ => {}
            }
        }
        if key == Key::Space && ctrl && !ro {
            self.comp = ops::completions(b).map(|(p, v)| (p, v, 0));
            return;
        }
        // mode kolom dengan papan ketik
        if m.alt && m.shift && matches!(key, Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight) {
            let a = self.col_from.filter(|_| !b.multi.is_empty() || !b.sel.is_empty()).unwrap_or_else(|| (b.sel.cur.line, vcol(&b.lines[b.sel.cur.line], 0, b.sel.cur.col)));
            self.col_from = Some(a);
            let last = self.col_to.filter(|_| !b.multi.is_empty() || !b.sel.is_empty()).unwrap_or(a);
            let t = match key {
                Key::ArrowUp => (last.0.saturating_sub(1), last.1),
                Key::ArrowDown => ((last.0 + 1).min(b.lines.len() - 1), last.1),
                Key::ArrowLeft => (last.0, last.1.saturating_sub(1)),
                _ => (last.0, last.1 + 1),
            };
            self.col_to = Some(t);
            column_select(b, a, t);
            return;
        }
        if !b.multi.is_empty() {
            match key {
                Key::Escape => {
                    b.multi.clear();
                    return;
                }
                Key::Backspace | Key::Delete if !ro => {
                    let back = key == Key::Backspace;
                    b.each(true, |b, s, _| {
                        let (x, y) = s.range();
                        if x != y {
                            return (x, y, String::new());
                        }
                        let q = match (back, ctrl) {
                            (true, true) => b.word_left(x),
                            (true, false) => b.left(x),
                            (false, true) => b.word_right(x),
                            (false, false) => b.right(x),
                        };
                        (q.min(x), q.max(x), String::new())
                    });
                    return;
                }
                Key::Enter if !ro => {
                    b.each(true, |b, s, _| {
                        let l = &b.lines[s.range().0.line];
                        let k = ops::indent_of(l).min(s.range().0.col);
                        (s.range().0, s.range().1, format!("\n{}", &l[..k]))
                    });
                    return;
                }
                Key::Tab if !ro && !ctrl => {
                    b.each(true, |_, s, _| (s.range().0, s.range().1, "    ".into()));
                    return;
                }
                Key::ArrowLeft | Key::ArrowRight | Key::Home | Key::End if !m.alt => {
                    b.map_sels(|b, s| {
                        let c = s.cur;
                        let q = match key {
                            Key::ArrowLeft if ctrl => b.word_left(c),
                            Key::ArrowLeft => b.left(c),
                            Key::ArrowRight if ctrl => b.word_right(c),
                            Key::ArrowRight => b.right(c),
                            Key::Home => Pos::new(c.line, 0),
                            _ => Pos::new(c.line, b.lines[c.line].len()),
                        };
                        Sel { anchor: if m.shift { s.anchor } else { q }, cur: q }
                    });
                    return;
                }
                Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => b.multi.clear(),
                _ => {}
            }
        }
        let wrap = b.wrap_cols();
        let mut mv = |b: &mut Buffer, p: Pos, goal: bool| {
            b.sel.cur = p;
            if !m.shift {
                b.sel.anchor = p;
            }
            if !goal {
                self.goal = None;
            }
        };
        let c = b.sel.cur;
        match key {
            Key::ArrowLeft if !m.alt => {
                let p = if !m.shift && !b.sel.is_empty() && !ctrl { b.sel.range().0 } else if ctrl { b.word_left(c) } else { b.left(c) };
                mv(b, p, false)
            }
            Key::ArrowRight if !m.alt => {
                let p = if !m.shift && !b.sel.is_empty() && !ctrl { b.sel.range().1 } else if ctrl { b.word_right(c) } else { b.right(c) };
                mv(b, p, false)
            }
            Key::ArrowUp | Key::ArrowDown if (m.alt || ctrl && m.shift) && !ro => {
                ops::move_lines(b, key == Key::ArrowUp);
                self.goal = None;
            }
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => {
                let n: isize = match key {
                    Key::ArrowUp => -1,
                    Key::ArrowDown => 1,
                    Key::PageUp => -(self.page as isize),
                    _ => self.page as isize,
                };
                if ctrl && matches!(key, Key::ArrowUp | Key::ArrowDown) {
                    self.scroll.y += n as f32 * o.size * 1.3;
                    return;
                }
                let (s, r) = sub_of(&b.lines[c.line], wrap, c.col);
                let goal = self.goal.unwrap_or_else(|| vcol(&b.lines[c.line], r.start, c.col));
                let row = (b.row_of_line(c.line) + s) as isize + n;
                let total = b.total_rows() as isize;
                let p = if row < 0 {
                    Pos::default()
                } else if row >= total {
                    b.end()
                } else {
                    let (line, sub) = b.line_of_row(row as usize);
                    let l = &b.lines[line];
                    let w = wrap_line(l, wrap);
                    let sub = sub.min(w.len() - 1);
                    let end = w.get(sub + 1).copied().unwrap_or(l.len());
                    let mut by = byte_at(l, w[sub]..end, goal);
                    if sub + 1 < w.len() && by >= end {
                        by = b.left(Pos::new(line, end)).col;
                    }
                    Pos::new(line, by)
                };
                self.goal = Some(goal);
                b.sel.cur = p;
                if !m.shift {
                    b.sel.anchor = p;
                }
            }
            Key::Home => {
                let p = if ctrl {
                    Pos::default()
                } else {
                    let l = &b.lines[c.line];
                    let (s, r) = sub_of(l, wrap, c.col);
                    let k = ops::indent_of(l);
                    if s == 0 && c.col != k { Pos::new(c.line, k) } else { Pos::new(c.line, r.start) }
                };
                mv(b, p, false)
            }
            Key::End => {
                let p = if ctrl {
                    b.end()
                } else {
                    let l = &b.lines[c.line];
                    let (_, r) = sub_of(l, wrap, c.col);
                    if r.end < l.len() { b.left(Pos::new(c.line, r.end)) } else { Pos::new(c.line, l.len()) }
                };
                mv(b, p, false)
            }
            Key::A if ctrl => b.sel = Sel { anchor: Pos::default(), cur: b.end() },
            _ if ro => {}
            Key::Enter if ctrl && m.alt => ops::blank_line(b, !m.shift),
            Key::Enter => {
                if m.shift || ctrl {
                    b.insert("\n", true)
                } else if !o.markdown {
                    ops::code_newline(b, o.lang.map(|l| l.id).unwrap_or(""))
                } else {
                    ops::newline(b)
                }
                self.goal = None;
            }
            Key::Tab if !ctrl => {
                if !ops::next_cell(b, m.shift) {
                    if m.shift { ops::outdent(b) } else { ops::indent(b) }
                }
                self.goal = None;
            }
            Key::Backspace | Key::Delete => {
                if b.sel.is_empty() {
                    let p = match (key == Key::Backspace, ctrl) {
                        (true, true) => b.word_left(c),
                        (true, false) => b.left(c),
                        (false, true) => b.word_right(c),
                        (false, false) => b.right(c),
                    };
                    b.sel = Sel { anchor: p.min(c), cur: p.max(c) };
                }
                if !b.sel.is_empty() {
                    // urutan undo: seleksi sebelum hapus adalah kursor awal
                    b.insert("", false);
                }
                self.goal = None;
            }
            Key::Z if ctrl && m.shift => {
                b.redo();
            }
            Key::Z if ctrl => {
                b.undo();
            }
            Key::Y if ctrl => {
                b.redo();
            }
            Key::D if ctrl => ops::duplicate(b),
            Key::L if ctrl => ops::delete_line(b),
            _ => {}
        }
    }
}
