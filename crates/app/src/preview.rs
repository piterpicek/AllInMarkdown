//! Penggambar pratinjau bergaya GitHub. Hanya blok yang terlihat yang digambar.
use aim_core::i18n::tr;
use crate::images::{Images, Pic};
use crate::md::{self, Al, Alert, Block, Inl, Item, Kind, Tree};
use crate::{hl, rich, theme};
use eframe::egui::{self, text::LayoutJob, text_selection::LabelSelectionState, vec2, Align, Color32, CornerRadius, Frame, Id, Label, Margin, Rect, RichText, Sense, Stroke, TextFormat, Ui};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum Act {
    Link(String),
    /// centang tugas pada offset byte
    Toggle(usize),
    /// blok diklik (indeks) untuk mode langsung
    Edit(usize, Option<(String, usize)>),
    /// klik ganda: lompat ke sumber
    Source(usize),
    /// pilih blok sebagai objek
    Object(usize),
}

#[derive(Default)]
pub struct View {
    pub tree: Tree,
    pub rev: u64,
    heights: Vec<f32>,
    width: f32,
    key: (u32, bool),
    details: HashMap<usize, bool>,
    /// gulir ke blok ini pada bingkai berikut
    pub jump: Option<usize>,
    pub set_y: Option<f32>,
    pub top_block: usize,
    pub top_frac: f32,
}

pub struct Ctx<'a> {
    pub images: &'a mut Images,
    pub dark: bool,
    pub size: f32,
    pub doc_dir: PathBuf,
    pub root: PathBuf,
    pub live: bool,
    pub acts: Vec<Act>,
    /// teks label yang diklik dan posisi karakternya
    pub caret: Option<(String, usize)>,
    /// mode Editor: keadaan teks kaya
    pub rich: Option<RichCx<'a>>,
    /// teks sumber (mode Editor)
    pub src: String,
}

pub struct RichCx<'a> {
    pub st: &'a rich::Rich,
    pub focused: bool,
    pub geoms: Vec<rich::Geom>,
    pub evs: Vec<rich::Ev>,
    pub revealed: bool,
}

impl View {
    pub fn update(&mut self, text: &str, rev: u64) {
        if self.rev != rev {
            let t = md::parse(text);
            // pertahankan tinggi blok awal yang sama agar gulir tidak melompat
            let same = t.blocks.iter().zip(&self.tree.blocks).take_while(|(a, b)| a.src == b.src).count();
            let max = t.blocks.len().min(self.tree.blocks.len()) - same;
            let tail = t.blocks.iter().rev().zip(self.tree.blocks.iter().rev()).take(max).take_while(|(a, b)| a.src.len() == b.src.len()).count();
            let keep: Vec<f32> = self.heights[self.heights.len().saturating_sub(tail)..].to_vec();
            self.heights.truncate(same);
            self.heights.resize(t.blocks.len() - keep.len(), -1.0);
            self.heights.extend(keep);
            self.tree = t;
            self.rev = rev;
        }
    }
    pub fn block_at(&self, off: usize) -> usize {
        self.tree.blocks.partition_point(|b| b.src.end <= off).min(self.tree.blocks.len().saturating_sub(1))
    }
    /// Perkiraan posisi gulir untuk blok.
    pub fn y_of(&self, i: usize, frac: f32, _size: f32) -> f32 {
        let h = |x: f32| if x >= 0.0 { x } else { 60.0 };
        14.0 + self.heights.iter().take(i).map(|x| h(*x)).sum::<f32>() + self.heights.get(i).map(|x| h(*x)).unwrap_or(0.0) * frac
    }
    pub fn anchor(&self, slug: &str) -> Option<usize> {
        fn has(b: &Block, s: &str) -> bool {
            match &b.kind {
                Kind::Heading(_, _, x) => x == s,
                Kind::Foot(n, _) => s.strip_prefix("fn-") == Some(n),
                Kind::Quote(_, v) | Kind::Details(_, v, _) => v.iter().any(|k| has(k, s)),
                _ => false,
            }
        }
        let want = aim_core::assets::url_decode(slug);
        let low = want.to_lowercase();
        self.tree.blocks.iter().position(|b| has(b, &want) || has(b, &low))
    }

    /// Gambar. `edit` = (blok pertama..terakhir digantikan, penggambar) pada mode langsung.
    pub fn ui(&mut self, ui: &mut Ui, cx: &mut Ctx, id: Id, mut edit: Option<(std::ops::Range<usize>, &mut dyn FnMut(&mut Ui))>) {
        let p = theme::pal(cx.dark);
        let outer = ui.available_rect_before_wrap();
        ui.painter().rect_filled(outer, 0.0, p.bg);
        let rect = outer.with_max_x(outer.right() - crate::ui::BAR);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt("pv-inner"));
        let outer_ui = ui;
        let ui = &mut inner;
        let mut sa = egui::ScrollArea::vertical().id_salt(id).auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if let Some(y) = self.set_y.take() {
            sa = sa.vertical_scroll_offset(y);
        }
        let out = sa.show(ui, |ui| {
            let full = ui.available_width();
            let w = (full - 48.0).clamp(160.0, 900.0);
            let key = ((cx.size * 10.0) as u32, cx.dark);
            if (self.width - w).abs() > 0.5 || self.key != key {
                self.width = w;
                self.key = key;
                self.heights.iter_mut().for_each(|h| *h = -1.0);
            }
            let left = ((full - w) / 2.0).clamp(24.0, 60.0);
            ui.add_space(14.0);
            let clip = ui.clip_rect();
            let mut top: Option<usize> = None;
            ui.horizontal_top(|ui| {
                ui.add_space(left);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                    let tree = std::mem::take(&mut self.tree);
                    let mut i = 0;
                    while i < tree.blocks.len() {
                        if let Some((r, f)) = &mut edit {
                            if r.contains(&i) || (r.start == r.end && r.start == i) {
                                f(ui);
                                ui.add_space(cx.size * 0.9);
                                i = r.end.max(if r.start == r.end { i } else { i + 1 });
                                *r = usize::MAX..usize::MAX;
                                continue;
                            }
                        }
                        let y = ui.cursor().top();
                        if self.jump == Some(i) {
                            let rr = Rect::from_min_size(egui::pos2(ui.cursor().left(), y - 6.0), vec2(10.0, 10.0));
                            ui.scroll_to_rect(rr, Some(Align::Min));
                            self.jump = None;
                            ui.ctx().request_repaint();
                        }
                        let h = self.heights[i];
                        let est = if h >= 0.0 { h } else { 60.0 };
                        let vis = y + est >= clip.top() - 200.0 && y <= clip.bottom() + 200.0;
                        if vis {
                            if top.is_none() && y + est > clip.top() + 1.0 {
                                top = Some(i);
                                self.top_frac = ((clip.top() - y) / est.max(1.0)).clamp(0.0, 1.0);
                            }
                            let b = &tree.blocks[i];
                            let r = ui.scope(|ui| block(ui, cx, &tree, b, &mut self.details, 0)).response;
                            let nh = ui.cursor().top() - y;
                            if h >= 0.0 && (nh - h).abs() > 0.5 {
                                ui.ctx().request_repaint();
                            }
                            self.heights[i] = nh;
                            // klik blok
                            let rr = Rect::from_min_max(egui::pos2(ui.max_rect().left(), y), egui::pos2(ui.max_rect().left() + w, ui.cursor().top()));
                            let clicked = ui.input(|k| k.pointer.primary_clicked() && k.pointer.interact_pos().map(|q| rr.contains(q) && clip.contains(q)).unwrap_or(false));
                            let dbl = ui.input(|k| k.pointer.button_double_clicked(egui::PointerButton::Primary) && k.pointer.interact_pos().map(|q| rr.contains(q) && clip.contains(q)).unwrap_or(false));
                            let top_layer = ui.input(|k| k.pointer.interact_pos()).map(|q| ui.ctx().layer_id_at(q) == Some(ui.layer_id())).unwrap_or(false);
                            if cx.rich.is_some() {
                                // objek (gambar, rumus, blok rumit): klik memilih, klik ganda membuka sumbernya
                                let q = ui.input(|k| k.pointer.interact_pos()).unwrap_or_default();
                                let text = cx.rich.as_ref().map(|r| r.geoms.iter().any(|g| g.rect.contains(q))).unwrap_or(false);
                                let own = matches!(b.kind, Kind::List { .. } | Kind::Table { .. } | Kind::Quote(..) | Kind::Code(..)) || b.inner.is_some() && !only_img(b);
                                if top_layer && !text && cx.acts.is_empty() && cx.rich.as_ref().map(|r| r.evs.is_empty()).unwrap_or(true) {
                                    if dbl {
                                        cx.acts.push(Act::Edit(i, None));
                                    } else if clicked && (!own || matches!(b.kind, Kind::Rule)) {
                                        cx.acts.push(Act::Object(i));
                                    }
                                }
                                if cx.rich.as_ref().map(|r| r.st.object == Some(i)).unwrap_or(false) {
                                    ui.painter().rect_stroke(rr.expand2(vec2(4.0, 1.0)), 0.0, Stroke::new(2.0, p.link), egui::StrokeKind::Outside);
                                }
                            } else if cx.live && clicked && top_layer && cx.acts.is_empty() {
                                let at = cx.caret.take();
                                cx.acts.push(Act::Edit(i, at));
                            } else if !cx.live && dbl && top_layer {
                                cx.acts.push(Act::Source(b.src.start));
                            }
                            let _ = r;
                        } else {
                            ui.allocate_space(vec2(w, est));
                        }
                        i += 1;
                    }
                    if let Some((r, f)) = &mut edit {
                        if r.start != usize::MAX {
                            f(ui);
                        }
                    }
                    self.tree = tree;
                });
            });
            if cx.live || cx.rich.is_some() {
                // area kosong di bawah: tambah blok
                let r = ui.allocate_response(vec2(full, (clip.height() * 0.5).max(80.0)), Sense::click());
                if r.clicked() && cx.acts.is_empty() {
                    cx.acts.push(Act::Edit(usize::MAX, None));
                }
            } else {
                ui.add_space(60.0);
            }
            self.top_block = top.unwrap_or(0);
        });
        let mut y = out.state.clamped_offset().y;
        let track = Rect::from_min_max(egui::pos2(outer.right() - crate::ui::BAR, outer.top()), outer.max);
        if crate::ui::vscroll(outer_ui, track, id.with("vs"), p, &mut y, out.content_size.y, out.inner_rect.height(), cx.size * 1.5) {
            self.set_y = Some(y);
            outer_ui.ctx().request_repaint();
        }
    }
}

fn job(tree: &Tree, v: &[Inl], cx: &Ctx, size: f32, bold: bool, color: Color32) -> (LayoutJob, Vec<(usize, usize, usize)>) {
    let p = theme::pal(cx.dark);
    let mut j = LayoutJob::default();
    let mut links = Vec::new();
    let mut n = 0;
    for i in v {
        match i {
            Inl::Text { s, st, link } | Inl::Atom { show: s, st, link, .. } => {
                let code = st & (md::CODE | md::KBD) != 0;
                // catatan kaki ditinggikan
                let sup = matches!(i, Inl::Atom { raw, .. } if raw.starts_with("[^"));
                let st = &(*st | if sup { md::SUP } else { 0 });
                let b = bold || st & md::BOLD != 0;
                let small = st & (md::SUB | md::SUP) != 0;
                let sz = size * if code { 0.88 } else if small { 0.75 } else { 1.0 };
                let fam = if code { if b { theme::mono_bold() } else { egui::FontFamily::Monospace } } else { theme::rfam(b, st & md::ITALIC != 0) };
                let col = if link.is_some() { p.link } else { color };
                let mut f = TextFormat { font_id: egui::FontId::new(sz, fam), color: col, line_height: Some(size * 1.5), valign: Align::Center, ..Default::default() };
                if st & md::SUP != 0 {
                    f.valign = Align::TOP;
                }
                if code {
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
                let t = s.clone();
                let k = t.chars().count();
                if let Some(l) = link {
                    links.push((n, n + k, *l));
                }
                j.append(&t, 0.0, f);
                n += k;
            }
            Inl::Br => {
                j.append("\n", 0.0, TextFormat { font_id: egui::FontId::new(size, theme::rfam(false, false)), color, line_height: Some(size * 1.5), ..Default::default() });
                n += 1;
            }
            Inl::Img { .. } => {}
        }
    }
    let _ = tree;
    (j, links)
}

/// Label teks dapat diseleksi dengan tautan yang bisa diklik.
fn label(ui: &mut Ui, cx: &mut Ctx, tree: &Tree, j: LayoutJob, links: &[(usize, usize, usize)], al: Al) {
    let mut j = j;
    j.wrap.max_width = ui.available_width();
    j.halign = match al {
        Al::Left => Align::LEFT,
        Al::Center => Align::Center,
        Al::Right => Align::RIGHT,
    };
    let g = ui.painter().layout_job(j);
    let h = g.size().y;
    let w = if al == Al::Left { g.size().x.min(ui.available_width()) } else { ui.available_width() };
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(1.0), h), Sense::click_and_drag());
    let pos = match al {
        Al::Left => rect.min,
        Al::Center => rect.center_top(),
        Al::Right => rect.right_top(),
    };
    LabelSelectionState::label_text_selection(ui, &resp, pos, g.clone(), ui.visuals().text_color(), Stroke::NONE);
    if cx.live && resp.clicked() {
        if let Some(q) = resp.interact_pointer_pos() {
            cx.caret = Some((g.text().to_string(), g.cursor_from_pos(q - pos).index.0));
        }
    }
    if resp.hovered() {
        if let Some(q) = resp.hover_pos() {
            let hit = |q: egui::Pos2| {
                let c = g.cursor_from_pos(q - pos).index.0;
                // hanya bila benar-benar di atas teks
                let r = g.pos_from_cursor(egui::text::CCursor::new(c));
                let near = (q.y - pos.y) >= r.top() - 2.0 && (q.y - pos.y) <= r.bottom() + 2.0 && ((q.x - pos.x) - r.center().x).abs() < 24.0;
                if near { links.iter().find(|l| c >= l.0 && c <= l.1).map(|l| l.2) } else { None }
            };
            if let Some(l) = hit(q) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                let u = tree.links[l].clone();
                if resp.clicked() {
                    cx.acts.push(Act::Link(u.clone()));
                }
                resp.on_hover_text_at_pointer(u);
            }
        }
    }
}

fn picture(ui: &mut Ui, cx: &mut Ctx, tree: &Tree, url: &str, alt: &str, w: Option<f32>, h: Option<f32>, link: Option<usize>) {
    let p = theme::pal(cx.dark);
    let avail = ui.max_rect().width().min(ui.available_width().max(60.0));
    let path = aim_core::assets::resolve(url, &cx.doc_dir, &cx.root);
    let ctx = ui.ctx().clone();
    let remote = aim_core::assets::is_remote(url) && !url.starts_with("data:");
    let mut msg = String::new();
    if remote {
        // 100% offline: gambar jarak jauh tidak pernah diunduh
        let t = if alt.is_empty() { url.to_string() } else { alt.to_string() };
        let r = ui.add(Label::new(RichText::new(format!("🖼 {t}")).color(p.muted).size(cx.size * 0.85).background_color(p.code_bg)).sense(Sense::click())).on_hover_text(format!("{}\n{url}", tr("Online images are not loaded (offline mode)")));
        if let (true, Some(l)) = (r.clicked(), link) {
            cx.acts.push(Act::Link(tree.links[l].clone()));
        }
        return;
    }
    let pic = if url.starts_with("data:") { cx.images.data(&ctx, url) } else if let Some(pt) = &path { cx.images.file(&ctx, pt, false) } else { &Pic::Loading };
    match pic {
        Pic::Ready(t, o) => {
            let (ow, oh) = (o[0] as f32, o[1] as f32);
            let mut s = match (w, h) {
                (Some(w), Some(h)) => vec2(w, h),
                (Some(w), None) => vec2(w, w * oh / ow.max(1.0)),
                (None, Some(h)) => vec2(h * ow / oh.max(1.0), h),
                _ => vec2(ow, oh),
            };
            if s.x > avail {
                s *= avail / s.x;
            }
            let img = egui::Image::new((t.id(), s)).sense(Sense::click());
            let r = ui.add(img);
            let r = if alt.is_empty() { r } else { r.on_hover_text(alt) };
            if let Some(l) = link {
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if r.clicked() {
                    cx.acts.push(Act::Link(tree.links[l].clone()));
                }
            }
        }
        Pic::Loading => {
            ui.add_sized(vec2(avail.min(w.unwrap_or(120.0)), 24.0), Label::new(RichText::new(tr("loading…")).color(p.muted)));
        }
        Pic::Failed(m) => msg = m.clone(),
    }
    if !msg.is_empty() {
        ui.label(RichText::new(format!("⚠ {}", if alt.is_empty() { url } else { alt })).color(p.caution).background_color(p.code_bg)).on_hover_text(format!("{msg}\n{url}"));
    }
}

fn only_img(b: &Block) -> bool {
    matches!(&b.kind, Kind::Para(v, _) if v.iter().any(|i| matches!(i, Inl::Img { .. })) && v.iter().all(|i| matches!(i, Inl::Img { .. } | Inl::Br) || matches!(i, Inl::Text { s, .. } if s.trim().is_empty())))
}

/// Gambar seleksi, teks, dan kursor satu potongan teks; tangani tetikus.
#[allow(clippy::too_many_arguments)]
fn rich_label(ui: &mut Ui, cx: &mut Ctx, start: usize, cells: &[rich::Cell], j: Option<LayoutJob>, al: Al, size: f32, bold: bool, color: Color32) {
    let p = theme::pal(cx.dark);
    let Some(r) = cx.rich.as_mut() else { return };
    let (mut job, lens) = rich::job(cells, p, size, bold, color);
    let wrap = j.is_none();
    if let Some(k) = j {
        job = k;
    }
    let avail = ui.available_width();
    job.wrap.max_width = if wrap { avail } else { f32::INFINITY };
    job.halign = match al {
        Al::Left => Align::LEFT,
        Al::Center => Align::Center,
        Al::Right => Align::RIGHT,
    };
    let g = ui.painter().layout_job(job);
    let h = g.size().y.max(size * 1.5);
    let (rect, resp) = ui.allocate_exact_size(vec2(if wrap { avail } else { g.size().x.max(avail) }.max(8.0), h), Sense::click_and_drag());
    let pos = match al {
        Al::Left => rect.min,
        Al::Center => rect.center_top(),
        Al::Right => rect.right_top(),
    };
    let geom = rich::Geom { start, pos, rect, galley: g.clone(), lens };
    if let Some((a, b)) = r.st.sel_in(start, cells.len()) {
        let (x, y) = (geom.caret(a), geom.caret(b));
        for row in &g.rows {
            let rr = row.rect().translate(pos.to_vec2());
            if rr.bottom() <= x.top() + 1.0 || rr.top() >= y.bottom() - 1.0 {
                continue;
            }
            let l = if x.top() >= rr.top() - 1.0 { x.left() } else { rr.left() };
            let e = if y.bottom() <= rr.bottom() + 1.0 { y.left() } else { rr.right() + 5.0 };
            ui.painter().rect_filled(Rect::from_min_max(egui::pos2(l, rr.top()), egui::pos2(e.max(l + 2.0), rr.bottom())), 0.0, p.sel);
        }
    }
    ui.painter().galley(pos, g, color);
    if r.st.leaf == Some(start) {
        let c = geom.caret(r.st.caret);
        if r.st.reveal {
            ui.scroll_to_rect(c.expand(24.0), None);
            r.revealed = true;
        }
        if r.focused {
            let t = ui.input(|i| i.time) - r.st.blink;
            if t % 1.06 < 0.53 {
                ui.painter().rect_filled(Rect::from_min_size(c.left_top(), vec2(1.6, c.height())), 0.0, p.fg);
            }
            ui.ctx().request_repaint_after_secs((0.53 - (t % 0.53)) as f32 + 0.01);
            ui.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput { purpose: Default::default(), rect, cursor_rect: c, should_interrupt_composition: false });
                o.mutable_text_under_cursor = true;
            });
        }
    }
    let (pressed, ptr, shift, ctrl) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.interact_pos(), i.modifiers.shift, i.modifiers.command));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    if let Some(q) = ptr {
        let idx = geom.hit(q);
        let link = cells.get(idx.min(cells.len().saturating_sub(1))).and_then(|c| c.link.as_ref()).map(|l| l.url.clone());
        if resp.is_pointer_button_down_on() && pressed {
            if let (Some(u), true) = (&link, ctrl) {
                cx.acts.push(Act::Link(u.clone()));
            } else {
                r.evs.push(rich::Ev::Press { start, idx, shift, clicks: 1 });
            }
        } else if resp.triple_clicked() {
            r.evs.push(rich::Ev::Press { start, idx, shift: false, clicks: 3 });
        } else if resp.double_clicked() {
            r.evs.push(rich::Ev::Press { start, idx, shift: false, clicks: 2 });
        } else if r.st.dragging && ui.input(|i| i.pointer.primary_down() && i.pointer.delta() != egui::Vec2::ZERO) && rect.contains(q) {
            r.evs.push(rich::Ev::Drag { start, idx });
        }
        if resp.hovered() {
            if let Some(u) = link {
                if ctrl {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                resp.on_hover_text_at_pointer(format!("{u}\n{}", tr("Ctrl+click to open")));
            }
        }
    }
    r.geoms.push(geom);
}

/// Teks blok: bisa disunting langsung pada mode Editor bila sumbernya diketahui.
#[allow(clippy::too_many_arguments)]
fn text(ui: &mut Ui, cx: &mut Ctx, tree: &Tree, v: &[Inl], inner: Option<&std::ops::Range<usize>>, size: f32, bold: bool, al: Al, color: Color32) {
    let Some(r) = inner.filter(|r| r.start <= r.end) else { return para(ui, cx, tree, v, size, bold, al, color) };
    let Some(rc) = &cx.rich else { return para(ui, cx, tree, v, size, bold, al, color) };
    let img = v.iter().any(|i| matches!(i, Inl::Img { .. }));
    let focus = rc.st.leaf == Some(r.start);
    let only = img && v.iter().all(|i| matches!(i, Inl::Img { .. } | Inl::Br) || matches!(i, Inl::Text { s, .. } if s.trim().is_empty()));
    if only {
        return para(ui, cx, tree, v, size, bold, al, color);
    }
    let cells = if focus { rc.st.cells.clone() } else { rich::cells(tree, v) };
    rich_label(ui, cx, r.start, &cells, None, al, size, bold, color);
    // gambar di tengah paragraf ditampilkan di bawah teksnya
    if img {
        for i in v {
            if let Inl::Img { url, alt, w, h, link, .. } = i {
                picture(ui, cx, tree, url, alt, *w, *h, *link);
            }
        }
    }
}

fn para(ui: &mut Ui, cx: &mut Ctx, tree: &Tree, v: &[Inl], size: f32, bold: bool, al: Al, color: Color32) {
    if !v.iter().any(|i| matches!(i, Inl::Img { .. })) {
        let (j, l) = job(tree, v, cx, size, bold, color);
        label(ui, cx, tree, j, &l, al);
        return;
    }
    // campuran teks dan gambar: kelompokkan berurutan
    let groups: Vec<&[Inl]> = v.chunk_by(|a, b| matches!(a, Inl::Img { .. }) == matches!(b, Inl::Img { .. }) || matches!(b, Inl::Text { s, .. } if s.trim().is_empty()) || matches!(a, Inl::Text { s, .. } if s.trim().is_empty())).collect();
    for g in groups {
        if g.iter().any(|i| matches!(i, Inl::Img { .. })) {
            let layout = match al {
                Al::Left => egui::Layout::left_to_right(Align::BOTTOM).with_main_wrap(true),
                Al::Center => egui::Layout::top_down(Align::Center),
                Al::Right => egui::Layout::top_down(Align::RIGHT),
            };
            // tinggi awal kecil: with_layout memakai seluruh sisa tinggi lalu gambar rata bawah
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 1.0), layout, |ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for i in g {
                    if let Inl::Img { url, alt, w, h, link, .. } = i {
                        picture(ui, cx, tree, url, alt, *w, *h, *link);
                    }
                }
            });
            ui.end_row_if();
        } else if g.iter().any(|i| !matches!(i, Inl::Br)) {
            let (j, l) = job(tree, g, cx, size, bold, color);
            label(ui, cx, tree, j, &l, al);
        }
    }
}

trait EndRow {
    fn end_row_if(&mut self);
}
impl EndRow for Ui {
    fn end_row_if(&mut self) {
        self.add_space(2.0);
    }
}

fn block(ui: &mut Ui, cx: &mut Ctx, tree: &Tree, b: &Block, det: &mut HashMap<usize, bool>, depth: usize) {
    let p = theme::pal(cx.dark);
    let sz = cx.size;
    let gap = sz * 0.95;
    match &b.kind {
        Kind::Heading(l, v, _) => {
            let k = [2.0, 1.5, 1.25, 1.0, 0.875, 0.85][(*l as usize - 1).min(5)];
            ui.add_space(sz * 0.45);
            text(ui, cx, tree, v, b.inner.as_ref(), sz * k, true, Al::Left, if *l == 6 { p.muted } else { p.fg });
            if *l <= 2 {
                ui.add_space(sz * 0.25);
                let r = ui.allocate_space(vec2(ui.available_width(), 1.0)).1;
                ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, p.border));
            }
            ui.add_space(gap * 0.8);
        }
        Kind::Para(v, al) => {
            text(ui, cx, tree, v, b.inner.as_ref(), sz, false, *al, p.fg);
            ui.add_space(gap);
        }
        Kind::Code(lang, c) => {
            code_block(ui, cx, lang, c, b.inner.as_ref());
            ui.add_space(gap);
        }
        Kind::Math(m) => {
            let m = md::math(m);
            let j = LayoutJob::single_section(m, TextFormat { font_id: egui::FontId::new(sz * 1.1, theme::rfam(false, true)), color: p.fg, ..Default::default() });
            label(ui, cx, tree, j, &[], Al::Center);
            ui.add_space(gap);
        }
        Kind::Quote(a, v) => {
            let (col, title) = match a {
                Some(Alert::Note) => (p.note, "ℹ  Note"),
                Some(Alert::Tip) => (p.tip, "✦  Tip"),
                Some(Alert::Important) => (p.important, "❗  Important"),
                Some(Alert::Warning) => (p.warning, "⚠  Warning"),
                Some(Alert::Caution) => (p.caution, "⛔  Caution"),
                None => (p.border, ""),
            };
            let x = ui.cursor().left();
            let y = ui.cursor().top();
            ui.horizontal_top(|ui| {
                ui.add_space(18.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    if !title.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(title).color(col).family(theme::rfam(true, false)).size(sz));
                        ui.add_space(6.0);
                    }
                    for (i, k) in v.iter().enumerate() {
                        match &k.kind {
                            Kind::Para(t, al) => {
                                text(ui, cx, tree, t, k.inner.as_ref(), sz, false, *al, if a.is_some() { p.fg } else { p.muted });
                                ui.add_space(if i + 1 < v.len() { gap } else { 3.0 });
                            }
                            _ => block(ui, cx, tree, k, det, depth + 1),
                        }
                    }
                });
            });
            let y1 = ui.cursor().top();
            ui.painter().rect_filled(Rect::from_min_max(egui::pos2(x, y), egui::pos2(x + 4.0, y1)), 0.0, col);
            ui.add_space(gap);
        }
        Kind::List { start, tight, items } => {
            list(ui, cx, tree, *start, *tight, items, det, depth);
            if depth == 0 || !*tight {
                ui.add_space(gap * 0.7);
            }
        }
        Kind::Table { al, head, rows, at } => {
            table(ui, cx, tree, al, head, rows, at, Id::unique(("tb", b.src.start)));
            ui.add_space(gap);
        }
        Kind::Rule => {
            ui.add_space(sz * 0.6);
            let r = ui.allocate_space(vec2(ui.available_width(), 4.0)).1;
            ui.painter().rect_filled(r, 0.0, p.border);
            ui.add_space(gap * 1.3);
        }
        Kind::Details(s, v, open) => {
            let o = det.get(&b.src.start).copied().unwrap_or(*open);
            let r = ui
                .horizontal(|ui| {
                    ui.label(RichText::new(if o { "▼" } else { "▶" }).size(sz * 0.7).color(p.fg));
                    let dflt = [Inl::Text { s: "Details".into(), st: 0, link: None }];
                    let (j, l) = job(tree, if s.is_empty() { &dflt } else { s }, cx, sz, false, p.fg);
                    label(ui, cx, tree, j, &l, Al::Left);
                })
                .response;
            let r = ui.interact(r.rect, Id::unique(("det", b.src.start)), Sense::click());
            if r.clicked() {
                det.insert(b.src.start, !o);
                cx.acts.push(Act::Toggle(usize::MAX));
            }
            ui.add_space(gap * 0.5);
            if o {
                for k in v {
                    block(ui, cx, tree, k, det, depth + 1);
                }
            }
        }
        Kind::Foot(n, v) => {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(format!("{n}.")).color(p.muted).size(sz * 0.85));
                ui.vertical(|ui| {
                    for k in v {
                        if let Kind::Para(t, al) = &k.kind {
                            text(ui, cx, tree, t, k.inner.as_ref(), sz * 0.85, false, *al, p.muted);
                        } else {
                            block(ui, cx, tree, k, det, depth + 1);
                        }
                    }
                });
            });
            ui.add_space(4.0);
        }
        Kind::Meta(v) => {
            let t = |s: &str| vec![Inl::Text { s: s.into(), st: 0, link: None }];
            let head: Vec<_> = v.iter().map(|k| t(&k.0)).collect();
            let row: Vec<_> = v.iter().map(|k| t(&k.1)).collect();
            if !head.is_empty() {
                let al = vec![Al::Left; head.len()];
                table(ui, cx, tree, &al, &head, &[row], &[], Id::unique(("meta", b.src.start)));
                ui.add_space(gap);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn list(ui: &mut Ui, cx: &mut Ctx, tree: &Tree, start: Option<u64>, tight: bool, items: &[Item], det: &mut HashMap<usize, bool>, depth: usize) {
    let p = theme::pal(cx.dark);
    let sz = cx.size;
    let font = egui::FontId::new(sz, theme::rfam(false, false));
    for (i, it) in items.iter().enumerate() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let ind = sz * 2.0;
            let (r, _) = ui.allocate_exact_size(vec2(ind, sz * 1.5), Sense::hover());
            if let Some((c, off)) = it.task {
                let bx = Rect::from_center_size(egui::pos2(r.right() - sz * 0.75, r.center().y + sz * 0.1), vec2(sz * 0.85, sz * 0.85));
                let re = ui.interact(bx.expand(3.0), Id::unique(("task", off)), Sense::click());
                if c {
                    ui.painter().rect_filled(bx, 2.0, p.link);
                    ui.painter().line_segment([bx.lerp_inside(vec2(0.2, 0.55)), bx.lerp_inside(vec2(0.42, 0.78))], Stroke::new(1.6, Color32::WHITE));
                    ui.painter().line_segment([bx.lerp_inside(vec2(0.42, 0.78)), bx.lerp_inside(vec2(0.82, 0.25))], Stroke::new(1.6, Color32::WHITE));
                } else {
                    ui.painter().rect_stroke(bx, 2.0, Stroke::new(1.0, p.muted), egui::StrokeKind::Inside);
                }
                if re.clicked() {
                    cx.acts.push(Act::Toggle(off));
                }
            } else if let Some(s) = start {
                ui.painter().text(egui::pos2(r.right() - sz * 0.45, r.center().y), egui::Align2::RIGHT_CENTER, format!("{}.", s + i as u64), font.clone(), p.fg);
            } else {
                let c = egui::pos2(r.right() - sz * 0.75, r.center().y + sz * 0.1);
                match depth {
                    0 => {
                        ui.painter().circle_filled(c, sz * 0.17, p.fg);
                    }
                    1 => {
                        ui.painter().circle_stroke(c, sz * 0.17, Stroke::new(1.0, p.fg));
                    }
                    _ => {
                        ui.painter().rect_filled(Rect::from_center_size(c, vec2(sz * 0.3, sz * 0.3)), 0.0, p.fg);
                    }
                }
            }
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                if let (Some(at), true) = (it.bare(&cx.src), cx.rich.is_some()) {
                    // butir kosong tetap bisa diketik
                    let cells = cx.rich.as_ref().filter(|r| r.st.leaf == Some(at)).map(|r| r.st.cells.clone()).unwrap_or_default();
                    rich_label(ui, cx, at, &cells, None, Al::Left, sz, false, p.fg);
                }
                for k in &it.blocks {
                    match &k.kind {
                        Kind::Para(v, al) if tight => {
                            text(ui, cx, tree, v, k.inner.as_ref(), sz, false, *al, p.fg);
                            ui.add_space(sz * 0.2);
                        }
                        _ => block(ui, cx, tree, k, det, depth + 1),
                    }
                }
            });
        });
    }
}

fn code_block(ui: &mut Ui, cx: &mut Ctx, lang: &str, c: &str, inner: Option<&std::ops::Range<usize>>) {
    let p = theme::pal(cx.dark);
    let sz = cx.size * 0.86;
    let r = Frame::new().fill(p.code_bg).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut j = LayoutJob { wrap: egui::text::TextWrapping::no_max_width(), ..Default::default() };
        for (i, l) in c.lines().enumerate() {
            let f = |col| TextFormat { font_id: theme::mono(sz), color: col, line_height: Some(sz * 1.4), ..Default::default() };
            if i > 0 {
                j.append("\n", 0.0, f(p.fg));
            }
            for (a, b, col) in hl::code(l, lang, p) {
                j.append(&l[a..b].replace('\t', "    "), 0.0, f(col));
            }
        }
        if let (Some(r), Some(rc)) = (inner, &cx.rich) {
            let focus = rc.st.leaf == Some(r.start);
            let cells = if focus { rc.st.cells.clone() } else { rich::code_cells(c) };
            let src: String = if focus { cells.iter().map(|c| if let rich::G::C(k) = c.g { k } else { '\n' }).collect() } else { c.to_string() };
            let mut j = LayoutJob { wrap: egui::text::TextWrapping::no_max_width(), ..Default::default() };
            let f = |col| TextFormat { font_id: theme::mono(sz), color: col, line_height: Some(sz * 1.4), ..Default::default() };
            for (i, l) in src.split('\n').enumerate() {
                if i > 0 {
                    j.append("\n", 0.0, f(p.fg));
                }
                for (a, b, col) in hl::code(l, lang, p) {
                    j.append(&l[a..b], 0.0, f(col));
                }
            }
            let start = r.start;
            egui::ScrollArea::horizontal().id_salt(("codeed", start)).auto_shrink([false, true]).show(ui, |ui| {
                rich_label(ui, cx, start, &cells, Some(j), Al::Left, sz, false, p.fg);
            });
            return;
        }
        egui::ScrollArea::horizontal().id_salt(aim_core::assets::hash(c.as_bytes())).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(Label::new(j).selectable(true).extend());
        });
    });
    let rect = r.response.rect;
    if ui.rect_contains_pointer(rect) {
        let b = Rect::from_min_size(egui::pos2(rect.right() - 62.0, rect.top() + 6.0), vec2(56.0, 20.0));
        if ui.put(b, egui::Button::new(RichText::new(tr("Copy")).size(11.0))).clicked() {
            ui.ctx().copy_text(c.to_string());
            cx.acts.push(Act::Toggle(usize::MAX));
        }
    }
    if !lang.is_empty() && !ui.rect_contains_pointer(rect) {
        ui.painter().text(egui::pos2(rect.right() - 10.0, rect.top() + 6.0), egui::Align2::RIGHT_TOP, lang, egui::FontId::new(10.0, theme::rfam(false, false)), p.muted);
    }
}

#[allow(clippy::too_many_arguments)]
fn table(ui: &mut Ui, cx: &mut Ctx, tree: &Tree, al: &[Al], head: &[Vec<Inl>], rows: &[Vec<Vec<Inl>>], at: &[Vec<std::ops::Range<usize>>], id: Id) {
    let p = theme::pal(cx.dark);
    let sz = cx.size;
    let n = head.len().max(rows.iter().map(|r| r.len()).max().unwrap_or(0));
    if n == 0 {
        return;
    }
    let (px, py) = (12.0, 6.0);
    let empty: Vec<Inl> = vec![];
    let cell = |r: usize, c: usize| -> &Vec<Inl> { if r == 0 { head.get(c).unwrap_or(&empty) } else { rows[r - 1].get(c).unwrap_or(&empty) } };
    // lebar alami dan minimum (kata terpanjang)
    let total = rows.len() + 1;
    let sample: Vec<usize> = (0..total.min(200)).collect();
    let mut nat = vec![20.0f32; n];
    let mut min = vec![20.0f32; n];
    for &r in &sample {
        for c in 0..n {
            let v = cell(r, c);
            // sel yang sedang disunting memakai isi lokalnya
            if let Some(rc) = &cx.rich {
                if let (Some(x), Some(l)) = (at.get(r).and_then(|x| x.get(c)), rc.st.leaf) {
                    if x.start == l {
                        let mut j = rich::job(&rc.st.cells, p, sz, r == 0, p.fg).0;
                        j.wrap.max_width = f32::INFINITY;
                        nat[c] = nat[c].max(ui.painter().layout_job(j).size().x + 6.0);
                    }
                }
            }
            let has_img = v.iter().any(|i| matches!(i, Inl::Img { .. }));
            let (mut j, _) = job(tree, v, cx, sz, r == 0, p.fg);
            j.wrap.max_width = f32::INFINITY;
            let w = ui.painter().layout_job(j).size().x + 2.0;
            nat[c] = nat[c].max(w).max(if has_img { 160.0 } else { 0.0 });
            let word = v.iter().map(|i| if let Inl::Text { s, .. } = i { s.split_whitespace().map(|w| w.chars().count()).max().unwrap_or(0) } else { 0 }).max().unwrap_or(0);
            min[c] = min[c].max((word.min(28) as f32 * sz * 0.56).min(w));
        }
    }
    let avail = ui.available_width() - n as f32 * 2.0 * px - 2.0;
    let sum: f32 = nat.iter().sum();
    let mut widths = nat.clone();
    if sum > avail {
        let ms: f32 = min.iter().sum();
        let extra: f32 = nat.iter().zip(&min).map(|(a, b)| a - b).sum();
        let k = ((avail - ms) / extra.max(1.0)).clamp(0.0, 1.0);
        widths = nat.iter().zip(&min).map(|(a, b)| b + (a - b) * k).collect();
    }
    let tw: f32 = widths.iter().sum::<f32>() + n as f32 * 2.0 * px;
    let draw = |ui: &mut Ui, cx: &mut Ctx| {
        let x0 = ui.cursor().left();
        let mut y = ui.cursor().top();
        let top = y;
        for r in 0..total {
            let bg = ui.painter().add(egui::Shape::Noop);
            let mut h = sz * 1.5;
            let mut x = x0;
            for (c, w) in widths.iter().enumerate() {
                let rect = Rect::from_min_size(egui::pos2(x + px, y + py), vec2(*w, 10_000.0));
                let mut ch = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt((id, r, c)));
                ch.spacing_mut().item_spacing = vec2(2.0, 0.0);
                text(&mut ch, cx, tree, cell(r, c), at.get(r).and_then(|x| x.get(c)), sz, r == 0, al.get(c).copied().unwrap_or(Al::Left), p.fg);
                h = h.max(ch.min_rect().height());
                x += w + 2.0 * px;
            }
            let rr = Rect::from_min_size(egui::pos2(x0, y), vec2(tw, h + 2.0 * py));
            if r > 0 && r % 2 == 0 {
                ui.painter().set(bg, egui::Shape::rect_filled(rr, 0.0, p.zebra));
            }
            let s = Stroke::new(1.0, p.border);
            ui.painter().hline(rr.x_range(), rr.top(), s);
            let mut x = x0;
            for w in &widths {
                ui.painter().vline(x, rr.y_range(), s);
                x += w + 2.0 * px;
            }
            ui.painter().vline(x, rr.y_range(), s);
            y = rr.bottom();
            if r + 1 == total {
                ui.painter().hline(rr.x_range(), y, s);
            }
        }
        ui.allocate_rect(Rect::from_min_max(egui::pos2(x0, top), egui::pos2(x0 + tw, y + 1.0)), Sense::hover());
    };
    if tw > ui.available_width() + 1.0 {
        egui::ScrollArea::horizontal().id_salt(id).auto_shrink([false, true]).show(ui, |ui| draw(ui, cx));
    } else {
        draw(ui, cx);
    }
}
