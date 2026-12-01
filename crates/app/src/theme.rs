//! Warna (palet GitHub terang/gelap) dan font sistem.
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Color32,
    pub chrome: Color32,
    pub fg: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub code_bg: Color32,
    pub link: Color32,
    pub head: Color32,
    pub string: Color32,
    pub keyword: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub code: Color32,
    pub line_hl: Color32,
    pub sel: Color32,
    pub zebra: Color32,
    pub note: Color32,
    pub tip: Color32,
    pub important: Color32,
    pub warning: Color32,
    pub caution: Color32,
    pub find: Color32,
    /// bingkai dialog dan menu
    pub frame: Color32,
    pub title_bg: Color32,
    pub menu_hl: Color32,
}

const fn c(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

pub const LIGHT: Pal = Pal {
    bg: c(0xffffff),
    chrome: c(0xf0f0f0),
    fg: c(0x1f2328),
    muted: c(0x656d76),
    border: c(0xd0d7de),
    code_bg: c(0xf3f5f7),
    link: c(0x0969da),
    head: c(0x0550ae),
    string: c(0x0a3069),
    keyword: c(0xcf222e),
    number: c(0x0550ae),
    comment: c(0x6e7781),
    code: c(0x116329),
    line_hl: c(0xeef0ff),
    sel: c(0xb4d7ff),
    zebra: c(0xf6f8fa),
    note: c(0x0969da),
    tip: c(0x1a7f37),
    important: c(0x8250df),
    warning: c(0x9a6700),
    caution: c(0xd1242f),
    find: c(0xffe38a),
    frame: c(0x8a8a8a),
    title_bg: c(0xffffff),
    menu_hl: c(0xcce8ff),
};
pub const DARK: Pal = Pal {
    bg: c(0x0d1117),
    chrome: c(0x1c2128),
    fg: c(0xe6edf3),
    muted: c(0x8d96a0),
    border: c(0x30363d),
    code_bg: c(0x161b22),
    link: c(0x4493f8),
    head: c(0x79c0ff),
    string: c(0xa5d6ff),
    keyword: c(0xff7b72),
    number: c(0x79c0ff),
    comment: c(0x8b949e),
    code: c(0x7ee787),
    line_hl: c(0x161b26),
    sel: c(0x264f78),
    zebra: c(0x161b22),
    note: c(0x4493f8),
    tip: c(0x3fb950),
    important: c(0xab7df8),
    warning: c(0xd29922),
    caution: c(0xf85149),
    find: c(0x7a5b00),
    frame: c(0x5a6270),
    title_bg: c(0x2b313a),
    menu_hl: c(0x2b4a6b),
};

pub fn pal(dark: bool) -> &'static Pal {
    if dark { &DARK } else { &LIGHT }
}

pub fn mono(s: f32) -> FontId {
    FontId::new(s, FontFamily::Monospace)
}
pub fn fam(bold: bool, italic: bool) -> FontFamily {
    match (bold, italic) {
        (false, false) => FontFamily::Proportional,
        (true, false) => FontFamily::Name("b".into()),
        (false, true) => FontFamily::Name("i".into()),
        (true, true) => FontFamily::Name("bi".into()),
    }
}
pub fn mono_bold() -> FontFamily {
    FontFamily::Name("mb".into())
}

/// Keluarga font bacaan (tampilan jadi); menu dan dialog tetap memakai Segoe UI.
pub fn rfam(bold: bool, italic: bool) -> FontFamily {
    FontFamily::Name(match (bold, italic) {
        (false, false) => "r".into(),
        (true, false) => "rb".into(),
        (false, true) => "ri".into(),
        (true, true) => "rbi".into(),
    })
}

/// Mengembalikan ascent (bacaan, editor) untuk menyejajarkan font cadangan.
pub fn install_fonts(ctx: &egui::Context, read: &str, mono: &str) -> (f32, f32) {
    use crate::fonts;
    // di luar Windows, font bawaan egui menjadi cadangan bila sistem minim font
    let mut d = if cfg!(windows) { FontDefinitions::empty() } else { FontDefinitions::default() };
    let spare: Vec<String> = d.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let spare_mono: Vec<String> = d.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let add = |d: &mut FontDefinitions, key: &str, file: &str| -> bool {
        match fonts::read(file) {
            Some((b, i)) => {
                let mut f = FontData::from_owned(b);
                f.index = i;
                d.font_data.insert(key.into(), Arc::new(f));
                true
            }
            None => false,
        }
    };
    let sym = add(&mut d, "sym", "seguisym.ttf");
    let ui = fonts::get(&fonts::READ, "Segoe UI");
    let rd = fonts::get(&fonts::READ, read);
    let mn = fonts::get(&fonts::MONO, mono);
    for (k, f) in [("p", ui.files[0]), ("pb", ui.files[1]), ("pi", ui.files[2]), ("pbi", ui.files[3])] {
        add(&mut d, k, f);
    }
    // font bacaan sama dengan UI: pakai data yang sama
    let rk: Vec<String> = if rd.name == ui.name {
        ["p", "pb", "pi", "pbi"].iter().map(|s| s.to_string()).collect()
    } else {
        ["r", "rb", "ri", "rbi"].iter().zip(rd.files).map(|(k, f)| if add(&mut d, k, f) { k.to_string() } else { "r".into() }).collect()
    };
    add(&mut d, "m", mn.files[0]);
    let mb = if add(&mut d, "mb", mn.files[1]) { "mb" } else { "m" };
    let mut fam = |f: FontFamily, keys: &[&str]| {
        let mut v: Vec<String> = keys.iter().map(|s| s.to_string()).collect();
        if sym {
            v.push("sym".into());
        }
        let mono = matches!(&f, FontFamily::Monospace) || matches!(&f, FontFamily::Name(n) if n.as_ref() == "mb");
        if mono && !v.iter().any(|k| k.starts_with('m') && d.font_data.contains_key(k)) {
            v.splice(0..0, spare_mono.iter().cloned());
        }
        v.extend(spare.iter().cloned());
        v.retain(|k| d.font_data.contains_key(k));
        v.dedup();
        d.families.insert(f, v);
    };
    fam(FontFamily::Proportional, &["p"]);
    fam(FontFamily::Name("b".into()), &["pb", "p"]);
    fam(FontFamily::Name("i".into()), &["pi", "p"]);
    fam(FontFamily::Name("bi".into()), &["pbi", "pb", "p"]);
    fam(FontFamily::Name("r".into()), &[&rk[0], "p"]);
    fam(FontFamily::Name("rb".into()), &[&rk[1], &rk[0], "p"]);
    fam(FontFamily::Name("ri".into()), &[&rk[2], &rk[0], "p"]);
    fam(FontFamily::Name("rbi".into()), &[&rk[3], &rk[1], &rk[0], "p"]);
    fam(FontFamily::Monospace, &["m", "p"]);
    fam(FontFamily::Name("mb".into()), &[mb, "m", "p"]);
    let asc = |f: &str| crate::fonts::read(f).and_then(|(b, i)| crate::fonts::ascent_at(&b, i)).unwrap_or(0.0);
    let out = (asc(rd.files[0]), asc(mn.files[0]));
    ctx.set_fonts(d);
    out
}

pub fn apply(ctx: &egui::Context, dark: bool) {
    let p = pal(dark);
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.chrome;
    v.window_fill = if dark { p.chrome } else { c(0xf2f2f2) };
    v.extreme_bg_color = p.bg;
    v.text_edit_bg_color = Some(p.bg);
    v.override_text_color = Some(p.fg);
    v.hyperlink_color = p.link;
    v.selection.bg_fill = p.menu_hl;
    v.selection.stroke = Stroke::new(1.0, p.fg);
    v.window_stroke = Stroke::new(1.0, p.frame);
    // warna kontrol mengikuti Windows: abu datar, biru muda saat disorot
    let (face, edge, hot, hot_edge, down, down_edge) = if dark {
        (c(0x2d333b), c(0x565d67), c(0x2b4a6b), c(0x4493f8), c(0x1f3a57), c(0x79c0ff))
    } else {
        (c(0xe1e1e1), c(0xadadad), c(0xe5f1fb), c(0x0078d7), c(0xcce4f7), c(0x005499))
    };
    let fg = Stroke::new(1.0, p.fg);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    for (k, fill, e) in [(&mut w.inactive, face, edge), (&mut w.hovered, hot, hot_edge), (&mut w.active, down, down_edge), (&mut w.open, hot, hot_edge)] {
        k.weak_bg_fill = fill;
        k.bg_fill = p.bg;
        k.bg_stroke = Stroke::new(1.0, e);
        k.fg_stroke = fg;
    }
    for k in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        k.corner_radius = egui::CornerRadius::ZERO;
        k.expansion = 0.0;
    }
    // tanpa sudut bulat, bayangan, dan animasi; teks tetap dihaluskan
    v.window_corner_radius = egui::CornerRadius::ZERO;
    v.menu_corner_radius = egui::CornerRadius::ZERO;
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    // sama untuk kedua slot: tema Windows tidak boleh memengaruhi bingkai pertama
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.all_styles_mut(|s| {
        s.animation_time = 0.0;
        s.scroll_animation = egui::style::ScrollAnimation::none();
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(8.0, 2.0);
        s.spacing.menu_margin = egui::Margin::same(2);
        s.spacing.scroll = egui::style::ScrollStyle { foreground_color: true, bar_width: 10.0, bar_inner_margin: 2.0, handle_min_length: 24.0, dormant_handle_opacity: 0.28, active_handle_opacity: 0.4, interact_handle_opacity: 0.6, ..egui::style::ScrollStyle::solid() };
        s.interaction.tooltip_delay = 0.4;
        for (k, sz) in [(egui::TextStyle::Body, 13.0), (egui::TextStyle::Button, 13.0), (egui::TextStyle::Small, 11.0), (egui::TextStyle::Heading, 17.0)] {
            s.text_styles.insert(k, FontId::new(sz, FontFamily::Proportional));
        }
        s.text_styles.insert(egui::TextStyle::Monospace, mono(13.0));
    });
}
