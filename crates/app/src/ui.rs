//! Widget bergaya Windows klasik: datar, siku, tanpa bayangan dan animasi.
use crate::theme::{self, Pal};
use eframe::egui::{self, vec2, Align, Align2, Color32, FontId, Frame, Id, Key, Layout, Margin, Order, Pos2, Rect, Sense, Stroke, Ui};

/// Bingkai dialog dengan bilah judul; mengembalikan true bila tombol ✕ ditekan.
fn chrome<R>(ui: &mut Ui, p: &Pal, title: &str, width: f32, f: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.set_width(width);
    let (bar, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    ui.painter().rect_filled(bar, 0.0, p.title_bg);
    ui.painter().text(bar.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, title, FontId::proportional(13.0), p.fg);
    let x = Rect::from_min_max(Pos2::new(bar.right() - 45.0, bar.top()), bar.max);
    let r = ui.interact(x, ui.scope_id().with("close"), Sense::click());
    let fg = if r.hovered() {
        ui.painter().rect_filled(x, 0.0, Color32::from_rgb(0xe8, 0x11, 0x23));
        Color32::WHITE
    } else {
        p.fg
    };
    let c = Rect::from_center_size(x.center(), vec2(10.0, 10.0));
    ui.painter().line_segment([c.left_top(), c.right_bottom()], Stroke::new(1.0, fg));
    ui.painter().line_segment([c.right_top(), c.left_bottom()], Stroke::new(1.0, fg));
    let out = Frame::new()
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            f(ui)
        })
        .inner;
    (out, r.clicked())
}

fn frame(p: &Pal) -> Frame {
    Frame::new().fill(p.chrome).stroke(Stroke::new(1.0, p.frame)).inner_margin(Margin::same(0))
}

/// Dialog modal yang bisa digeser, tanpa meredupkan latar. (hasil, minta tutup)
pub fn dialog<R>(ctx: &egui::Context, dark: bool, id: &str, title: &str, width: f32, f: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let p = theme::pal(dark);
    let screen = ctx.content_rect();
    // penghalang klik ke jendela utama
    egui::Area::new(Id::unique("dlg-block")).order(Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
        ui.allocate_rect(screen, Sense::click_and_drag());
    });
    let r = egui::Window::new(title)
        .id(Id::unique(("dlg", id)))
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .order(Order::Foreground)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(screen.center())
        .frame(frame(p))
        .show(ctx, |ui| chrome(ui, p, title, width, f));
    let (out, x) = r.and_then(|r| r.inner).expect("jendela dialog selalu terbuka");
    let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    (out, x || esc)
}

/// Jendela kecil tak-modal di pojok kanan bawah.
pub fn tool_window<R>(ctx: &egui::Context, dark: bool, id: &str, title: &str, width: f32, f: impl FnOnce(&mut Ui) -> R) -> bool {
    let p = theme::pal(dark);
    egui::Window::new(title)
        .id(Id::unique(("tool", id)))
        .title_bar(false)
        .resizable(false)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -34.0))
        .frame(frame(p))
        .show(ctx, |ui| chrome(ui, p, title, width, f).1)
        .and_then(|r| r.inner)
        .unwrap_or(false)
}

/// Baris tombol rata kanan; yang pertama adalah tombol utama.
pub fn buttons(ui: &mut Ui, names: &[&str]) -> Option<usize> {
    ui.add_space(6.0);
    let mut hit = None;
    let size = vec2(ui.available_width(), 26.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        for (i, n) in names.iter().enumerate().rev() {
            let mut b = egui::Button::new(*n).min_size(vec2(84.0, 24.0));
            if i == 0 {
                b = b.stroke(Stroke::new(1.5, Color32::from_rgb(0, 0x78, 0xd7)));
            }
            if ui.add(b).clicked() {
                hit = Some(i);
            }
        }
    });
    hit
}

/// Kotak kelompok dengan judul, seperti group box Windows.
pub fn group<R>(ui: &mut Ui, p: &Pal, title: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    let top = ui.cursor().top() + 7.0;
    let left = ui.cursor().left();
    let w = ui.available_width();
    let r = Frame::new()
        .inner_margin(Margin { left: 12, right: 12, top: 20, bottom: 10 })
        .show(ui, |ui| {
            ui.set_width(w - 24.0);
            f(ui)
        });
    let rect = Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + w, r.response.rect.bottom()));
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    let g = ui.painter().layout_no_wrap(title.to_string(), FontId::proportional(12.5), p.fg);
    let tr = Rect::from_min_size(Pos2::new(left + 10.0, top - g.size().y / 2.0), g.size()).expand2(vec2(4.0, 0.0));
    ui.painter().rect_filled(tr, 0.0, p.chrome);
    ui.painter().galley(Pos2::new(left + 10.0, top - g.size().y / 2.0), g, p.fg);
    r.inner
}

pub const BAR: f32 = 17.0;

/// Bilah gulir vertikal klasik (panah, lintasan, batang). true bila offset berubah.
#[allow(clippy::too_many_arguments)]
pub fn vscroll(ui: &Ui, track: Rect, id: Id, p: &Pal, offset: &mut f32, content: f32, view: f32, line: f32) -> bool {
    let painter = ui.painter_at(track);
    let dark = p.bg.r() < 128;
    let (bg, th, hot, down) = if dark { (p.chrome, Color32::from_gray(77), Color32::from_gray(110), Color32::from_gray(140)) } else { (Color32::from_gray(0xf0), Color32::from_gray(0xc2), Color32::from_gray(0xa6), Color32::from_gray(0x60)) };
    painter.rect_filled(track, 0.0, bg);
    let max = (content - view).max(0.0);
    let before = *offset;
    let mut off = offset.clamp(0.0, max);
    let up = Rect::from_min_size(track.min, vec2(track.width(), BAR));
    let dn = Rect::from_min_max(Pos2::new(track.left(), track.bottom() - BAR), track.max);
    for (r, dir, n) in [(up, -1.0f32, "up"), (dn, 1.0, "dn")] {
        let re = ui.interact(r, id.with(n), Sense::click_and_drag());
        if max > 0.0 && re.hovered() {
            painter.rect_filled(r, 0.0, if re.is_pointer_button_down_on() { down } else { th });
        }
        // tahan untuk terus menggulir
        if max > 0.0 && re.is_pointer_button_down_on() {
            off += dir * line * ui.input(|i| if i.pointer.primary_pressed() { 3.0 } else { i.stable_dt.min(0.05) * 30.0 });
            ui.ctx().request_repaint();
        }
        let c = r.center();
        let t = if max > 0.0 { p.fg } else { p.muted.gamma_multiply(0.5) };
        painter.add(egui::Shape::convex_polygon(vec![c + vec2(-4.0, -dir * 2.0), c + vec2(4.0, -dir * 2.0), c + vec2(0.0, dir * 2.5)], t, Stroke::NONE));
    }
    let lane = Rect::from_min_max(Pos2::new(track.left(), up.bottom()), Pos2::new(track.right(), dn.top()));
    if max > 0.0 && lane.height() > 30.0 {
        let h = (view / content * lane.height()).clamp(24.0, lane.height());
        let span = (lane.height() - h).max(1.0);
        let re = ui.interact(lane, id.with("lane"), Sense::click_and_drag());
        let thumb = |o: f32| Rect::from_min_size(Pos2::new(lane.left(), lane.top() + o / max * span), vec2(lane.width(), h));
        let grab = id.with("grab");
        if re.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            if let Some(q) = re.interact_pointer_pos() {
                let t = thumb(off);
                if t.y_range().contains(q.y) {
                    ui.data_mut(|d| d.insert_temp(grab, q.y - t.top()));
                } else {
                    // klik lintasan = satu halaman
                    off += if q.y < t.top() { -view * 0.9 } else { view * 0.9 };
                }
            }
        }
        if let (Some(g), Some(q), true) = (ui.data(|d| d.get_temp::<f32>(grab)), ui.input(|i| i.pointer.interact_pos()), ui.input(|i| i.pointer.primary_down())) {
            off = ((q.y - g - lane.top()) / span).clamp(0.0, 1.0) * max;
        } else {
            ui.data_mut(|d| d.remove::<f32>(grab));
        }
        off = off.clamp(0.0, max);
        let held = ui.data(|d| d.get_temp::<f32>(grab)).is_some();
        painter.rect_filled(thumb(off).shrink2(vec2(1.0, 0.0)), 0.0, if held { down } else if re.hovered() { hot } else { th });
    }
    *offset = off.clamp(0.0, max);
    (*offset - before).abs() > 0.01
}

pub const GUTTER: f32 = 26.0;

/// Butir menu: kolom centang, teks, pintasan rata kanan.
pub fn item(ui: &mut Ui, p: &Pal, check: Option<bool>, text: &str, key: &str, enabled: bool) -> bool {
    let font = FontId::proportional(13.0);
    let col = if enabled { p.fg } else { p.muted.gamma_multiply(0.7) };
    let t = ui.painter().layout_no_wrap(text.to_string(), font.clone(), col);
    let k = ui.painter().layout_no_wrap(key.to_string(), font, if enabled { p.fg } else { col });
    let w = GUTTER + t.size().x + if key.is_empty() { 24.0 } else { 36.0 + k.size().x + 16.0 };
    let (r, re) = ui.allocate_at_least(vec2(w, 23.0), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && re.hovered() {
        ui.painter().rect_filled(r, 0.0, p.menu_hl);
    }
    if check == Some(true) {
        let c = Rect::from_center_size(Pos2::new(r.left() + GUTTER / 2.0, r.center().y), vec2(9.0, 8.0));
        let s = Stroke::new(1.6, p.fg);
        ui.painter().line_segment([c.lerp_inside(vec2(0.0, 0.55)), c.lerp_inside(vec2(0.35, 0.95))], s);
        ui.painter().line_segment([c.lerp_inside(vec2(0.35, 0.95)), c.lerp_inside(vec2(1.0, 0.05))], s);
    }
    ui.painter().galley(Pos2::new(r.left() + GUTTER, r.center().y - t.size().y / 2.0), t, col);
    ui.painter().galley(Pos2::new(r.right() - 16.0 - k.size().x, r.center().y - k.size().y / 2.0), k, col);
    let hit = re.clicked();
    if hit {
        ui.close();
    }
    hit
}

pub fn sep(ui: &mut Ui, p: &Pal) {
    let (r, _) = ui.allocate_at_least(vec2(40.0, 7.0), Sense::hover());
    ui.painter().hline((r.left() + GUTTER)..=r.right(), r.center().y, Stroke::new(1.0, p.border));
}

/// Submenu dengan indentasi sejajar kolom teks.
pub fn submenu<R>(ui: &mut Ui, text: &str, f: impl FnOnce(&mut Ui) -> R) {
    let sp = ui.painter().layout_no_wrap("          ".into(), FontId::proportional(13.0), Color32::BLACK).size().x / 10.0;
    let pad = " ".repeat(((GUTTER - ui.spacing().button_padding.x) / sp.max(1.0)).round() as usize);
    ui.menu_button(format!("{pad}{text}"), f);
}

pub fn popup_style(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.set_min_width(190.0);
}
