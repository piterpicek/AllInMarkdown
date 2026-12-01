//! Menu, bilah alat, panel samping, tab, dialog.
use aim_core::i18n::{tr, trf};
use crate::{
    app::{commands, shown_key, App, Cmd, Home, Modal, Op},
    images::Pic,
    preview::Ctx,
    store::Mode,
    theme, ui as w,
};
use aim_core::{assets, textfile};
use eframe::egui::{self, vec2, Align, Color32, Frame, Id, Key, Label, Layout, Margin, Rect, RichText, Sense, Stroke, Ui};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{atomic::Ordering, mpsc::channel},
    time::{Duration, Instant, SystemTime},
};

// ---------------- sistem

pub fn reveal(p: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", p.display())).spawn();
}
/// Buka berkas gambar/folder dengan aplikasi bawaan Windows.
pub fn shell_open(p: &Path) {
    let _ = std::process::Command::new("explorer").arg(p).spawn();
}

fn shortcut(ui: &Ui, s: &Option<egui::KeyboardShortcut>) -> String {
    s.map(|s| ui.ctx().format_shortcut(&s)).unwrap_or_default()
}

// ---------------- menu & alat

pub fn menu(app: &mut App, ui: &mut Ui) {
    let mut run: Option<Cmd> = None;
    let mut open: Option<PathBuf> = None;
    let mut lang: Option<String> = None;
    let mut langdir = false;
    let mut enc = None;
    let mut eol = None;
    let mut syn = None;
    let cmds = commands();
    let p = theme::pal(app.st.dark);
    let dir = app.docs.get(app.active).map(|d| (d.buf.can_undo(), d.buf.can_redo())).unwrap_or_default();
    egui::Panel::top("menu").show_separator_line(false).frame(Frame::new().fill(p.bg).inner_margin(Margin::symmetric(2, 0))).show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.spacing_mut().button_padding = vec2(7.0, 3.0);
            let item = |ui: &mut Ui, run: &mut Option<Cmd>, c: Cmd, on: Option<bool>| {
                let Some((_, n, s)) = cmds.iter().find(|x| x.0 == c) else { return };
                let sc = match shown_key(c) {
                    "" => shortcut(ui, s),
                    k => k.to_string(),
                };
                let en = match c {
                    Cmd::Undo => dir.0,
                    Cmd::Redo => dir.1,
                    _ => true,
                };
                if w::item(ui, p, on, tr(n), &sc, en) {
                    *run = Some(c);
                }
            };
            let top = |ui: &mut Ui, t: &str, f: &mut dyn FnMut(&mut Ui)| {
                ui.menu_button(t, |ui| {
                    w::popup_style(ui);
                    f(ui)
                });
            };
            top(ui, tr("File"), &mut |ui| {
                for c in [Cmd::New, Cmd::Open, Cmd::OpenDir] {
                    item(ui, &mut run, c, None);
                }
                w::submenu(ui, tr("Recent"), |ui| {
                    w::popup_style(ui);
                    if app.st.recent.is_empty() && app.st.recent_dirs.is_empty() {
                        w::item(ui, p, None, tr("(empty)"), "", false);
                    }
                    for r in app.st.recent_dirs.iter().take(6).chain(app.st.recent.iter()) {
                        if w::item(ui, p, None, &r.display().to_string(), "", true) {
                            open = Some(r.clone());
                        }
                    }
                });
                w::sep(ui, p);
                for c in [Cmd::Save, Cmd::SaveAs, Cmd::SaveAll] {
                    item(ui, &mut run, c, None);
                }
                item(ui, &mut run, Cmd::Autosave, Some(app.st.autosave));
                w::sep(ui, p);
                item(ui, &mut run, Cmd::Convert, None);
                w::sep(ui, p);
                for c in [Cmd::Close, Cmd::CloseAll, Cmd::Exit] {
                    item(ui, &mut run, c, None);
                }
            });
            let group = |ui: &mut Ui, run: &mut Option<Cmd>, t: &str, ops: &[Op]| {
                w::submenu(ui, t, |ui| {
                    w::popup_style(ui);
                    for o in ops {
                        item(ui, run, Cmd::Op(*o), None);
                    }
                });
            };
            top(ui, tr("Edit"), &mut |ui| {
                for c in [Cmd::Undo, Cmd::Redo] {
                    item(ui, &mut run, c, None);
                }
                w::sep(ui, p);
                for c in [Cmd::Cut, Cmd::Copy, Cmd::Paste, Cmd::Op(Op::SelectAll)] {
                    item(ui, &mut run, c, None);
                }
                w::sep(ui, p);
                use Op::*;
                group(ui, &mut run, tr("Insert"), &[DateShort, DateLong]);
                group(ui, &mut run, tr("Copy to clipboard"), &[CopyPath, CopyName, CopyDir]);
                group(ui, &mut run, tr("Indent"), &[Indent, Outdent]);
                group(ui, &mut run, tr("Convert case to"), &[Upper, Lower, Proper, Sentence, Invert]);
                group(ui, &mut run, tr("Line operations"), &[Dup, DelLine, LineUp, LineDown, Transpose, Join, SplitL, BlankAbove, BlankBelow, SortAsc, SortDesc, SortNum, Reverse, Dedup, NoEmpty]);
                group(ui, &mut run, tr("Comment"), &[Comment, BlockComment]);
                group(ui, &mut run, tr("Blank operations"), &[TrimEnd, TrimStart, TrimBoth, TabToSpace, SpaceToTab]);
                w::sep(ui, p);
                group(ui, &mut run, tr("Multi-select"), &[SelNext, SelAll]);
                item(ui, &mut run, Cmd::Op(Complete), None);
                w::sep(ui, p);
                w::submenu(ui, tr("Text style"), |ui| {
                    w::popup_style(ui);
                    for c in [Cmd::Bold, Cmd::Italic, Cmd::Strike, Cmd::Code, Cmd::Link] {
                        item(ui, &mut run, c, None);
                    }
                });
                w::sep(ui, p);
                let ro = app.docs.get(app.active).map(|d| d.read_only).unwrap_or(false);
                item(ui, &mut run, Cmd::Op(ReadOnly), Some(ro));
                item(ui, &mut run, Cmd::Palette, None);
            });
            top(ui, tr("Search"), &mut |ui| {
                for c in [Cmd::Find, Cmd::FindFiles, Cmd::FindNext, Cmd::FindPrev, Cmd::Op(Op::FindSel), Cmd::Replace] {
                    item(ui, &mut run, c, None);
                }
                w::sep(ui, p);
                for c in [Cmd::Goto, Cmd::Op(Op::Brace)] {
                    item(ui, &mut run, c, None);
                }
                w::sep(ui, p);
                for o in [Op::Mark, Op::MarkNext, Op::MarkPrev, Op::MarkClear] {
                    item(ui, &mut run, Cmd::Op(o), None);
                }
            });
            top(ui, tr("Insert"), &mut |ui| {
                w::submenu(ui, tr("Heading"), |ui| {
                    w::popup_style(ui);
                    for n in [1, 2, 3, 4, 0] {
                        item(ui, &mut run, Cmd::H(n), None);
                    }
                });
                for c in [Cmd::Image, Cmd::Table, Cmd::CodeBlock, Cmd::Bullet, Cmd::Number, Cmd::Task, Cmd::Quote] {
                    item(ui, &mut run, c, None);
                }
                w::submenu(ui, tr("GitHub alert"), |ui| {
                    w::popup_style(ui);
                    for n in 0..5 {
                        item(ui, &mut run, Cmd::Alert(n), None);
                    }
                });
                for c in [Cmd::Details, Cmd::Math, Cmd::Rule, Cmd::Toc] {
                    item(ui, &mut run, c, None);
                }
                w::sep(ui, p);
                item(ui, &mut run, Cmd::FormatTable, None);
                w::submenu(ui, tr("Table"), |ui| {
                    w::popup_style(ui);
                    for n in 0..4 {
                        item(ui, &mut run, Cmd::TableOp(n), None);
                    }
                });
            });
            top(ui, tr("View"), &mut |ui| {
                let m = app.docs.get(app.active).map(|d| d.mode).unwrap_or_default();
                for (k, _) in Mode::ALL {
                    item(ui, &mut run, Cmd::Mode(k), Some(m == k));
                }
                w::sep(ui, p);
                item(ui, &mut run, Cmd::Sidebar, Some(app.st.sidebar));
                item(ui, &mut run, Cmd::Wrap, Some(app.st.wrap));
                item(ui, &mut run, Cmd::Numbers, Some(app.st.numbers));
                item(ui, &mut run, Cmd::Whitespace, Some(app.st.whitespace));
                item(ui, &mut run, Cmd::Guides, Some(app.st.guides));
                w::sep(ui, p);
                item(ui, &mut run, Cmd::Full, Some(app.full));
                item(ui, &mut run, Cmd::OnTop, Some(app.on_top));
                w::sep(ui, p);
                for c in [Cmd::ZoomIn, Cmd::ZoomOut, Cmd::Zoom0] {
                    item(ui, &mut run, c, None);
                }
            });
            top(ui, tr("Encoding"), &mut |ui| {
                if let Some(d) = app.docs.get(app.active) {
                    enc = encoding_menu(ui, p, d.enc).or(enc);
                    w::sep(ui, p);
                    for e in [textfile::Eol::CrLf, textfile::Eol::Lf, textfile::Eol::Cr] {
                        if w::item(ui, p, Some(d.eol == e), e.name(), "", true) {
                            eol = Some(e);
                        }
                    }
                }
            });
            top(ui, tr("Syntax"), &mut |ui| {
                let cur = app.docs.get(app.active).and_then(|d| d.lang());
                egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for l in crate::lang::LANGS {
                        if w::item(ui, p, Some(cur.map(|c| c.id) == Some(l.id)), l.name, "", true) {
                            syn = Some(l);
                        }
                    }
                });
            });
            top(ui, tr("Project"), &mut |ui| {
                for c in [Cmd::Repo, Cmd::Scaffold, Cmd::Collect, Cmd::Check] {
                    item(ui, &mut run, c, None);
                }
            });
            top(ui, tr("Settings"), &mut |ui| {
                item(ui, &mut run, Cmd::Prefs, None);
                w::submenu(ui, tr("Language"), |ui| {
                    w::popup_style(ui);
                    for (code, name) in &app.langs {
                        if w::item(ui, p, Some(app.st.lang == *code), name, "", true) {
                            lang = Some(code.clone());
                        }
                    }
                    w::sep(ui, p);
                    if w::item(ui, p, None, tr("Open translation folder"), "", true) {
                        langdir = true;
                    }
                });
                item(ui, &mut run, Cmd::Dark, Some(app.st.dark));
                w::sep(ui, p);
                item(ui, &mut run, Cmd::Assoc, None);
            });
            top(ui, tr("Help"), &mut |ui| item(ui, &mut run, Cmd::About, None));
        });
    });
    if let Some(p) = open {
        app.open(&p);
    }
    if let Some(l) = lang {
        app.set_lang(&l);
    }
    if let Some((e, reopen)) = enc {
        set_encoding(app, e, reopen);
    }
    if let Some(d) = app.docs.get_mut(app.active) {
        if let Some(e) = eol {
            d.eol = e;
            d.buf.mark_dirty();
        }
        if let Some(l) = syn {
            d.lang = Some(l);
            d.live = None;
            d.rich.clear();
            d.view.rev = 0;
        }
    }
    if langdir {
        app.open_lang_dir();
    }
    if let Some(c) = run {
        app.run(c, &ui.ctx().clone());
    }
}

/// Strip tipis setinggi jendela untuk membuka/menutup panel samping.
pub fn strip(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    let open = app.st.sidebar;
    egui::Panel::left("strip").exact_size(13.0).resizable(false).show_separator_line(false).frame(Frame::new().fill(p.chrome)).show(ui, |ui| {
        let r = ui.max_rect();
        let re = ui.interact(r, Id::unique("strip-btn"), Sense::click());
        if re.hovered() {
            ui.painter().rect_filled(r, 0.0, p.menu_hl);
        }
        ui.painter().vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0, p.border));
        let c = r.center();
        let d = if open { -2.5 } else { 2.5 };
        ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-d, -5.0), c + vec2(d, 0.0), c + vec2(-d, 5.0)], p.fg, Stroke::NONE));
        for k in [-34.0f32, -28.0, -22.0, 22.0, 28.0, 34.0] {
            ui.painter().circle_filled(c + vec2(0.0, k), 1.0, p.muted);
        }
        if re.on_hover_text(if open { tr("Hide side panel") } else { tr("Show side panel") }).clicked() {
            app.st.sidebar = !open;
        }
    });
}

pub fn toolbar(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    let mut run = None;
    let names = commands();
    let mode = app.docs.get(app.active).map(|d| d.mode).unwrap_or_default();
    egui::Panel::top("tools").frame(Frame::new().fill(p.chrome).inner_margin(Margin::symmetric(6, 3))).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut b = |ui: &mut Ui, t: RichText, c: Cmd| {
                let n = names.iter().find(|x| x.0 == c);
                let tip = n.map(|x| format!("{} {}", tr(x.1), x.2.map(|s| format!("({})", ui.ctx().format_shortcut(&s))).unwrap_or_default())).unwrap_or_default();
                if ui.add(egui::Button::new(t.size(13.0)).frame_when_inactive(false).min_size(vec2(26.0, 22.0))).on_hover_text(tip).clicked() {
                    run = Some(c);
                }
            };
            let t = RichText::new;
            b(ui, t("🗋"), Cmd::New);
            b(ui, t("📂"), Cmd::Open);
            b(ui, t("💾"), Cmd::Save);
            ui.separator();
            b(ui, t("↶"), Cmd::Undo);
            b(ui, t("↷"), Cmd::Redo);
            ui.separator();
            b(ui, t("B").family(theme::fam(true, false)), Cmd::Bold);
            b(ui, t("I").family(theme::fam(false, true)), Cmd::Italic);
            b(ui, t("S").strikethrough(), Cmd::Strike);
            b(ui, t("‹›").monospace(), Cmd::Code);
            b(ui, t("H1"), Cmd::H(1));
            b(ui, t("H2"), Cmd::H(2));
            b(ui, t("H3"), Cmd::H(3));
            ui.separator();
            b(ui, t("•≡"), Cmd::Bullet);
            b(ui, t("1."), Cmd::Number);
            b(ui, t("☑"), Cmd::Task);
            b(ui, t("❝"), Cmd::Quote);
            b(ui, t("{ }").monospace(), Cmd::CodeBlock);
            b(ui, t("▦"), Cmd::Table);
            b(ui, t("🔗"), Cmd::Link);
            b(ui, t("🖼"), Cmd::Image);
            ui.separator();
            b(ui, t("🔍"), Cmd::Find);
            b(ui, t(tr("PDF→MD")), Cmd::Convert);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (m, n) in Mode::ALL.iter().rev() {
                    if ui.selectable_label(mode == *m && !app.home_active, tr(n)).clicked() {
                        run = Some(Cmd::Mode(*m));
                    }
                }
            });
        });
    });
    if let Some(c) = run {
        app.run(c, &ui.ctx().clone());
    }
}

pub fn status(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    let msg = if app.status.1.elapsed() < Duration::from_secs(12) { app.status.0.clone() } else { String::new() };
    let home = app.home_active;
    let mut goto = false;
    let mut enc = None;
    egui::Panel::bottom("status").frame(Frame::new().fill(p.chrome).inner_margin(Margin::symmetric(8, 2))).show(ui, |ui| {
        ui.horizontal(|ui| {
            let Some(d) = app.docs.get_mut(app.active).filter(|_| !home) else {
                ui.label(RichText::new(msg).size(12.0));
                return;
            };
            let (w, ch) = d.counts();
            let c = d.buf.sel.cur;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.visuals_mut().button_frame = false;
                let small = |s: String| RichText::new(s).size(12.0);
                ui.menu_button(small(d.enc.name()), |ui| {
                    w::popup_style(ui);
                    enc = encoding_menu(ui, p, d.enc);
                });
                ui.menu_button(small(d.eol.name().into()), |ui| {
                    for e in [textfile::Eol::CrLf, textfile::Eol::Lf, textfile::Eol::Cr] {
                        if ui.selectable_label(d.eol == e, e.name()).clicked() {
                            d.eol = e;
                            d.buf.mark_dirty();
                            ui.close();
                        }
                    }
                });
                ui.label(small(d.lang().map(|l| l.name).unwrap_or(tr("Plain text")).into()));
                let sel = if d.buf.sel.is_empty() { String::new() } else { format!("  |  {}", trf("Sel {0}", &[&d.buf.selected().chars().count()])) };
                let col = d.buf.lines[c.line][..c.col].chars().count() + 1;
                if ui.add(egui::Button::new(small(format!("{}{sel}", trf("Ln {0}, Col {1}", &[&(c.line + 1), &col])))).frame(false)).clicked() {
                    goto = true;
                }
                ui.label(small(trf("{0} words  {1} characters  {2} lines", &[&w, &ch, &d.buf.lines.len()])));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(small(msg)).truncate());
                });
            });
        });
    });
    if let Some((e, reopen)) = enc {
        set_encoding(app, e, reopen);
    }
    if goto {
        app.run(Cmd::Goto, &ui.ctx().clone());
    }
}

/// (encoding, baca ulang dari disk)
pub fn encoding_menu(ui: &mut Ui, p: &theme::Pal, cur: textfile::Enc) -> Option<(textfile::Enc, bool)> {
    let mut hit = None;
    for (t, reopen) in [(tr("Save with encoding"), false), (tr("Reopen with encoding"), true)] {
        w::submenu(ui, t, |ui| {
            w::popup_style(ui);
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for e in textfile::Enc::UNICODE.into_iter().chain(textfile::LEGACY.iter().map(|x| textfile::Enc::Legacy(x.1))) {
                    if w::item(ui, p, Some(cur == e), &e.name(), "", true) {
                        hit = Some((e, reopen));
                    }
                }
            });
        });
    }
    hit
}
pub fn set_encoding(app: &mut App, e: textfile::Enc, reopen: bool) {
    let Some(d) = app.docs.get_mut(app.active) else { return };
    if !reopen {
        if d.enc != e {
            d.enc = e;
            d.buf.mark_dirty();
        }
        return;
    }
    if d.buf.dirty() {
        return app.say(tr("Save or undo your changes before reopening with another encoding"));
    }
    if let Err(x) = d.reopen_as(e) {
        app.say(trf("Failed: {0}", &[&x]));
    }
}

/// Bilah pemberitahuan konflik berkas.
pub fn notice(app: &mut App, ui: &mut Ui) {
    if app.ask_default {
        let p = theme::pal(app.st.dark);
        let mut act = 0;
        egui::Panel::top("askdef").frame(Frame::new().fill(p.menu_hl).inner_margin(Margin::symmetric(10, 4))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("AllInMarkdown is not your default app for .md files."));
                if ui.button(tr("Set as default…")).clicked() {
                    act = 1;
                }
                if ui.button(tr("Not now")).clicked() {
                    act = 2;
                }
                if ui.button(tr("Don't ask again")).clicked() {
                    act = 3;
                }
            });
        });
        if act > 0 {
            app.ask_default = false;
            app.st.check_default &= act != 3;
        }
        if act == 1 {
            app.run(Cmd::Assoc, &ui.ctx().clone());
        }
    }
    if app.home_active {
        return;
    }
    let Some(d) = app.docs.get_mut(app.active) else { return };
    if !d.conflict && !d.missing {
        return;
    }
    let mut act = 0;
    let t = if d.missing { tr("This file was deleted or moved on disk.") } else { tr("Another program changed this file while you have unsaved changes.") };
    let miss = d.missing;
    egui::Panel::top("notice").frame(Frame::new().fill(Color32::from_rgb(255, 243, 205)).inner_margin(Margin::symmetric(10, 4))).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("⚠ {t}")).color(Color32::from_rgb(90, 70, 0)));
            if !miss && ui.button(tr("Reload from disk")).clicked() {
                act = 1;
            }
            if ui.button(if miss { tr("Save again") } else { tr("Overwrite with mine") }).clicked() {
                act = 2;
            }
            if !miss && ui.button(tr("Ignore")).clicked() {
                act = 3;
            }
        });
    });
    match act {
        1 => {
            let _ = d.reload();
        }
        2 => {
            app.save_at(app.active, false);
        }
        3 => d.conflict = false,
        _ => {}
    }
}

pub fn tabs(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    let (mut go, mut close, mut home) = (None, None, false);
    let mut mv: Option<(usize, usize)> = None;
    egui::Panel::top("tabs").frame(Frame::new().fill(p.chrome).inner_margin(Margin::symmetric(2, 0))).show(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt("tabsc").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let tab = |ui: &mut Ui, text: &str, active: bool, dirty: Option<bool>, tip: &str, id: Id| -> (egui::Response, bool) {
                    let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(12.5), p.fg);
                    let w = g.size().x + if dirty.is_some() { 46.0 } else { 22.0 };
                    let (_, rect) = ui.allocate_space(vec2(w, 25.0));
                    let r = ui.interact(rect, id, Sense::click_and_drag());
                    let bg = if active {
                        p.bg
                    } else if r.hovered() {
                        p.code_bg
                    } else {
                        p.chrome
                    };
                    ui.painter().rect_filled(rect, 0.0, bg);
                    if active {
                        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(rect.width(), 2.5)), 0.0, Color32::from_rgb(0xfa, 0xa0, 0x32));
                    }
                    ui.painter().vline(rect.right(), rect.y_range(), Stroke::new(1.0, p.border));
                    let mut x = rect.left() + 9.0;
                    if let Some(k) = dirty {
                        ui.painter().circle_filled(egui::pos2(x + 2.0, rect.center().y), 4.0, if k { Color32::from_rgb(0xd1, 0x24, 0x2f) } else { Color32::from_rgb(0x2d, 0x7f, 0xd3) });
                        x += 12.0;
                    }
                    let y = rect.center().y - g.size().y / 2.0;
                    ui.painter().galley(egui::pos2(x, y), g, p.fg);
                    let mut cl = false;
                    if dirty.is_some() {
                        let c = Rect::from_center_size(egui::pos2(rect.right() - 11.0, rect.center().y), vec2(15.0, 15.0));
                        let k = ui.interact(c, id.with("x"), Sense::click());
                        if active || r.hovered() || k.hovered() {
                            if k.hovered() {
                                ui.painter().rect_filled(c, 3.0, p.border);
                            }
                            let s = Stroke::new(1.2, p.muted);
                            let i = c.shrink(4.5);
                            ui.painter().line_segment([i.left_top(), i.right_bottom()], s);
                            ui.painter().line_segment([i.right_top(), i.left_bottom()], s);
                        }
                        cl = k.clicked() || r.middle_clicked();
                    }
                    if active && !r.dragged() && ui.input(|i| i.pointer.any_released()) {
                        r.scroll_to_me(None);
                    }
                    (if tip.is_empty() { r } else { r.on_hover_text(tip) }, cl)
                };
                if let Some(h) = &app.home {
                    let n = h.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(h.dir.display().to_string());
                    let (r, _) = tab(ui, &format!("🏠 {n}"), app.home_active, None, tr("Repository view"), Id::unique("hometab"));
                    home |= r.clicked();
                }
                let mut rects = Vec::new();
                for (i, d) in app.docs.iter().enumerate() {
                    let tip = d.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                    let dirty = d.buf.dirty() && !(d.path.is_none() && d.buf.len_bytes() == 0);
                    let (r, c) = tab(ui, &d.name, i == app.active && !app.home_active, Some(dirty), &tip, Id::unique(("tab", d.uid)));
                    if c {
                        close = Some(i);
                    } else if r.clicked() {
                        go = Some(i);
                    }
                    if r.drag_stopped() {
                        if let Some(q) = ui.input(|i| i.pointer.interact_pos()) {
                            mv = Some((i, q.x as usize));
                        }
                    }
                    rects.push(r.rect);
                }
                if let Some((i, x)) = mv {
                    mv = rects.iter().position(|r| (r.left()..r.right()).contains(&(x as f32))).map(|j| (i, j));
                }
                if ui.add(egui::Button::new("+").frame(false).min_size(vec2(24.0, 24.0))).on_hover_text(tr("New document")).clicked() {
                    go = Some(usize::MAX);
                }
            });
        });
        ui.painter().hline(ui.max_rect().x_range(), ui.min_rect().bottom(), Stroke::new(1.0, p.border));
    });
    if home {
        app.home_active = true;
    }
    match go {
        Some(usize::MAX) => app.new_doc(),
        Some(i) => {
            app.active = i;
            app.home_active = false;
            app.docs[i].ed.want_focus = true;
        }
        None => {}
    }
    if let Some((a, b)) = mv.filter(|m| m.0 != m.1) {
        let d = app.docs.remove(a);
        app.docs.insert(b.min(app.docs.len()), d);
        app.active = b.min(app.docs.len() - 1);
    }
    if let Some(i) = close {
        app.close_at(i, false);
    }
}

pub fn findbar(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    let mut act = 0;
    egui::Panel::top("find").frame(Frame::new().fill(p.chrome).inner_margin(Margin::symmetric(8, 4))).show(ui, |ui| {
        let f = &mut app.find;
        ui.horizontal(|ui| {
            ui.label(tr("Find"));
            let r = ui.add(egui::TextEdit::singleline(&mut f.q).desired_width(240.0).id(Id::unique("findq")));
            if f.focus {
                f.focus = false;
                r.request_focus();
                if let Some(mut s) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                    use egui::text::{CCursor, CCursorRange};
                    s.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(f.q.chars().count()))));
                    s.store(ui.ctx(), r.id);
                }
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                act = if ui.input(|i| i.modifiers.shift) { 2 } else { 1 };
                r.request_focus();
            }
            if r.changed() {
                act = 6;
            }
            if ui.button("▲").on_hover_text(tr("Previous (Shift+F3)")).clicked() {
                act = 2;
            }
            if ui.button("▼").on_hover_text(tr("Next (F3)")).clicked() {
                act = 1;
            }
            ui.toggle_value(&mut f.case, "Aa").on_hover_text(tr("Match case"));
            ui.toggle_value(&mut f.word, "|ab|").on_hover_text(tr("Whole word"));
            ui.toggle_value(&mut f.regex, ".*").on_hover_text(tr("Regular expression"));
            ui.toggle_value(&mut f.ext, "\\n").on_hover_text(tr("Extended: \\n, \\t"));
            if !f.err.is_empty() {
                ui.colored_label(p.caution, &f.err);
            } else if !f.q.is_empty() {
                ui.label(trf("{0} results", &[&f.hits.len()]));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("✕").on_hover_text(tr("Close (Esc)")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    act = 5;
                }
                ui.toggle_value(&mut f.replace, tr("Replace"));
            });
        });
        if f.replace {
            ui.horizontal(|ui| {
                ui.label(tr("Replace"));
                ui.add(egui::TextEdit::singleline(&mut f.with).desired_width(236.0));
                if ui.button(tr("Replace")).clicked() {
                    act = 3;
                }
                if ui.button(tr("Replace all")).clicked() {
                    act = 4;
                }
            });
        }
    });
    match act {
        1 => app.find_step(false),
        2 => app.find_step(true),
        3 => app.replace_one(),
        4 => app.replace_all(),
        5 => {
            app.find.open = false;
            if let Some(d) = app.docs.get_mut(app.active) {
                d.ed.want_focus = true;
            }
        }
        6 => {
            // cari sambil mengetik mulai dari awal seleksi
            if let Some(d) = app.docs.get_mut(app.active) {
                let a = d.buf.sel.range().0;
                d.buf.sel = crate::buffer::Sel::at(a);
            }
            if !app.find.q.is_empty() {
                app.find_step(false);
            }
        }
        _ => {}
    }
}

// ---------------- panel samping

#[derive(Default)]
pub struct Tree {
    open: HashSet<PathBuf>,
    cache: HashMap<PathBuf, (Instant, Vec<(PathBuf, bool)>)>,
}
impl Tree {
    pub fn expand(&mut self, p: PathBuf) {
        self.open.insert(p);
    }
    pub fn refresh(&mut self) {
        self.cache.clear();
    }
    fn list(&mut self, d: &Path) -> Vec<(PathBuf, bool)> {
        if let Some((t, v)) = self.cache.get(d) {
            if t.elapsed() < Duration::from_secs(3) {
                return v.clone();
            }
        }
        let mut v: Vec<(PathBuf, bool)> = fs::read_dir(d).map(|r| r.flatten().filter(|e| e.file_name() != ".git").map(|e| (e.path(), e.file_type().map(|t| t.is_dir()).unwrap_or(false))).collect()).unwrap_or_default();
        v.sort_by_key(|(p, d)| (!*d, p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()));
        self.cache.insert(d.into(), (Instant::now(), v.clone()));
        v
    }
    fn rows(&mut self, d: &Path, depth: usize, out: &mut Vec<(PathBuf, bool, usize)>) {
        if depth > 20 {
            return;
        }
        for (p, dir) in self.list(d) {
            let o = dir && self.open.contains(&p);
            out.push((p.clone(), dir, depth));
            if o {
                self.rows(&p, depth + 1, out);
            }
        }
    }
}

fn file_icon(p: &Path, dir: bool) -> &'static str {
    if dir {
        "📁"
    } else if assets::is_markdown(p) {
        "📝"
    } else if assets::is_image(p) {
        "🖼"
    } else if assets::ext(p).as_deref() == Some("pdf") {
        "📕"
    } else {
        "📄"
    }
}

pub fn sidebar(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    egui::Panel::left("side").default_size(230.0).size_range(150.0..=520.0).resizable(true).frame(Frame::new().fill(p.chrome).inner_margin(Margin::same(4))).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            for (i, n) in [tr("Files"), tr("Outline"), tr("Search"), tr("Assets")].iter().enumerate() {
                ui.selectable_value(&mut app.st.side_tab, i as u8, *n);
            }
        });
        ui.separator();
        match app.st.side_tab {
            1 => outline(app, ui),
            2 => search(app, ui),
            3 => asset_panel(app, ui),
            _ => files(app, ui),
        }
    });
}

fn row(ui: &mut Ui, w: f32, text: &str, indent: f32, active: bool, p: &theme::Pal, color: Color32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(w, 20.0), Sense::click());
    if active {
        ui.painter().rect_filled(rect, 2.0, p.sel);
    } else if r.hovered() {
        ui.painter().rect_filled(rect, 2.0, p.border.gamma_multiply(0.5));
    }
    let pt = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    pt.text(egui::pos2(rect.left() + 4.0 + indent, rect.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.5), color);
    r
}

fn files(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    let Some(ws) = app.ws() else {
        ui.add_space(8.0);
        ui.label(tr("No folder is open."));
        if ui.button(tr("Open folder…")).clicked() {
            app.run(Cmd::OpenDir, &ui.ctx().clone());
        }
        if ui.button(tr("Create repository structure…")).clicked() {
            app.run(Cmd::Scaffold, &ui.ctx().clone());
        }
        return;
    };
    let mut rows = Vec::new();
    app.tree.rows(&ws, 0, &mut rows);
    let cur = app.docs.get(app.active).and_then(|d| d.path.clone()).filter(|_| !app.home_active);
    let mut open = None;
    let mut act: Option<(PathBuf, u8)> = None;
    let head = row(ui, ui.available_width(), &format!("📁 {}", ws.file_name().map(|n| n.to_string_lossy().to_uppercase()).unwrap_or(ws.display().to_string())), 0.0, false, p, p.fg);
    if head.clicked() {
        act = Some((ws.clone(), 9));
    }
    let menu = |ui: &mut Ui, f: &Path, dir: bool, act: &mut Option<(PathBuf, u8)>| {
        let d = if dir { f.to_path_buf() } else { f.parent().unwrap().to_path_buf() };
        w::popup_style(ui);
        let mut it = |ui: &mut Ui, t: &str, f: PathBuf, n: u8| {
            if w::item(ui, p, None, t, "", true) {
                *act = Some((f, n));
            }
        };
        it(ui, tr("New document…"), d.clone(), 1);
        it(ui, tr("New folder…"), d.clone(), 2);
        if dir {
            it(ui, tr("View as repository"), f.into(), 9);
        }
        w::sep(ui, p);
        if !dir && assets::ext(f).as_deref() == Some("pdf") {
            it(ui, tr("Convert to Markdown…"), f.into(), 7);
        }
        if !dir && assets::is_image(f) {
            it(ui, tr("Insert into document"), f.into(), 8);
        }
        it(ui, tr("Rename…"), f.into(), 3);
        it(ui, tr("Delete (to Recycle Bin)…"), f.into(), 4);
        w::sep(ui, p);
        it(ui, tr("Show in Explorer"), f.into(), 5);
        it(ui, tr("Copy path"), f.into(), 6);
    };
    head.context_menu(|ui| menu(ui, &ws, true, &mut act));
    egui::ScrollArea::both().id_salt("files").auto_shrink(false).show_rows(ui, 20.0, rows.len(), |ui, r| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        for (f, dir, d) in &rows[r] {
            let n = f.file_name().unwrap_or_default().to_string_lossy();
            let arrow = if *dir { if app.tree.open.contains(f) { "▾ " } else { "▸ " } } else { "   " };
            let re = row(ui, w, &format!("{arrow}{} {n}", file_icon(f, *dir)), *d as f32 * 14.0, cur.as_deref() == Some(f), p, p.fg);
            if re.clicked() {
                if *dir {
                    if !app.tree.open.remove(f) {
                        app.tree.open.insert(f.clone());
                    }
                } else {
                    open = Some(f.clone());
                }
            }
            re.context_menu(|ui| menu(ui, f, *dir, &mut act));
        }
    });
    if let Some(f) = open {
        app.open(&f);
    }
    if let Some((f, n)) = act {
        match n {
            1 => app.modal = Some(Modal::NewFile(f, "dokumen.md".into(), false)),
            2 => app.modal = Some(Modal::NewFile(f, "folder".into(), true)),
            3 => {
                let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
                app.modal = Some(Modal::Rename(f, n));
            }
            4 => app.modal = Some(Modal::Delete(f)),
            5 => reveal(&f),
            6 => ui.ctx().copy_text(f.display().to_string()),
            7 => app.convert_dialog(vec![f]),
            8 => app.insert_image_file(&f),
            _ => {
                app.set_home(&f);
                app.home_active = true;
            }
        }
    }
}

fn outline(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    let home = app.home_active;
    let Some(d) = app.docs.get_mut(app.active).filter(|_| !home) else { return };
    let line = d.buf.sel.cur.line;
    let hs = d.heads().to_vec();
    if hs.is_empty() {
        ui.weak(tr("This document has no headings."));
        return;
    }
    let min = hs.iter().map(|h| h.level).min().unwrap_or(1);
    let cur = hs.iter().rposition(|h| h.line <= line);
    let mut go = None;
    egui::ScrollArea::vertical().id_salt("outline").auto_shrink(false).show_rows(ui, 20.0, hs.len(), |ui, r| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        for i in r {
            let h = &hs[i];
            if row(ui, w, &h.text, (h.level - min) as f32 * 14.0, cur == Some(i), p, p.fg).clicked() {
                go = Some((h.line, h.slug.clone()));
            }
        }
    });
    if let Some((l, slug)) = go {
        if d.mode == Mode::Editor {
            app.jump_line(l);
            return;
        }
        let crate::doc::Doc { ed, buf, view, mode, live, .. } = d;
        *live = None;
        ed.goto(buf, crate::buffer::Pos::new(l, 0));
        ed.scroll.y = buf.row_of_line(l) as f32 * ed.row_h;
        if *mode != Mode::Source {
            view.jump = view.anchor(&slug);
        }
    }
}

fn search(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    let r = ui.add(egui::TextEdit::singleline(&mut app.search.q).hint_text(tr("Find in all files…")).desired_width(f32::INFINITY));
    if app.search.focus {
        app.search.focus = false;
        r.request_focus();
    }
    let go = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.search.case, "Aa");
        if (ui.button(tr("Find")).clicked() || go) && !app.search.q.is_empty() {
            match app.ws() {
                None => app.say(tr("Open a folder first (Ctrl+Shift+O)")),
                Some(ws) => {
                    app.search.stop.store(true, Ordering::Relaxed);
                    app.search.stop = Default::default();
                    app.search.results.clear();
                    let (tx, rx) = channel();
                    app.search.rx = Some(rx);
                    let (q, case, stop, ctx) = (app.search.q.clone(), app.search.case, app.search.stop.clone(), ui.ctx().clone());
                    std::thread::spawn(move || {
                        let Ok(re) = regex::RegexBuilder::new(&regex::escape(&q)).case_insensitive(!case).build() else { return };
                        let mut n = 0;
                        assets::walk(&ws, &mut |f| {
                            if stop.load(Ordering::Relaxed) || n > 5000 {
                                return;
                            }
                            let ok = assets::ext(f).map(|e| matches!(e.as_str(), "md" | "markdown" | "txt" | "mdown" | "mkd" | "rst" | "toml" | "json" | "yml" | "yaml" | "html" | "csv" | "rs" | "py" | "js" | "ts" | "css")).unwrap_or(true);
                            if !ok || fs::metadata(f).map(|m| m.len() > 8 << 20).unwrap_or(true) {
                                return;
                            }
                            let Ok(b) = fs::read(f) else { return };
                            if b.iter().take(1000).any(|c| *c == 0) {
                                return;
                            }
                            let (t, _) = textfile::decode(&b);
                            for (i, l) in t.lines().enumerate() {
                                if re.is_match(l) {
                                    n += 1;
                                    let _ = tx.send((f.to_path_buf(), i, l.trim().chars().take(160).collect()));
                                }
                            }
                        });
                        drop(tx);
                        ctx.request_repaint();
                    });
                }
            }
        }
        if app.search.rx.is_some() {
            ui.label(tr("searching…"));
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        } else if !app.search.results.is_empty() {
            ui.weak(trf("{0} results", &[&app.search.results.len()]));
        }
    });
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut app.search.with).hint_text(tr("Replace with…")).desired_width((ui.available_width() - 100.0).max(60.0)));
        let n = app.search.results.len();
        if ui.add_enabled(n > 0 && app.search.rx.is_none(), egui::Button::new(tr("Replace all"))).clicked() {
            app.modal = Some(Modal::ReplaceFiles(n));
        }
    });
    let mut go = None;
    let ws = app.ws().unwrap_or_default();
    egui::ScrollArea::vertical().id_salt("sres").auto_shrink(false).show_rows(ui, 36.0, app.search.results.len(), |ui, r| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        for (f, l, t) in &app.search.results[r] {
            let (rect, re) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
            if re.hovered() {
                ui.painter().rect_filled(rect, 2.0, p.border.gamma_multiply(0.5));
            }
            let pt = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            let rel = f.strip_prefix(&ws).unwrap_or(f).display();
            pt.text(rect.min + vec2(4.0, 2.0), egui::Align2::LEFT_TOP, format!("{rel}:{}", l + 1), egui::FontId::proportional(11.0), p.muted);
            pt.text(rect.min + vec2(4.0, 17.0), egui::Align2::LEFT_TOP, t, egui::FontId::proportional(12.5), p.fg);
            if re.clicked() {
                go = Some((f.clone(), *l));
            }
        }
    });
    if let Some((f, l)) = go {
        open_line(app, &f, l);
    }
}

fn open_line(app: &mut App, f: &Path, l: usize) {
    if app.open(f) {
        app.jump_line(l);
    }
}

pub fn project_root(app: &App) -> Option<PathBuf> {
    app.ws().or_else(|| app.docs.get(app.active).filter(|d| d.path.is_some()).map(|d| d.root(None)))
}

fn asset_panel(app: &mut App, ui: &mut Ui) {
    let p = theme::pal(app.st.dark);
    let Some(root) = project_root(app) else {
        ui.label(tr("Open a folder or save the document to use the assets folder."));
        return;
    };
    let dir = root.join(assets::DIR);
    if app.asset_list.0.map(|t| t.elapsed() > Duration::from_secs(4)).unwrap_or(true) {
        let mut v: Vec<PathBuf> = Vec::new();
        assets::walk(&dir, &mut |f| {
            if assets::is_image(f) {
                v.push(f.into());
            }
        });
        v.sort();
        app.asset_list = (Some(Instant::now()), v);
    }
    ui.horizontal(|ui| {
        if ui.button(tr("+ Image")).on_hover_text(tr("Copy an image into assets and insert it")).clicked() {
            app.run(Cmd::Image, &ui.ctx().clone());
        }
        if ui.button(tr("Check")).on_hover_text(tr("Find broken links and unused assets")).clicked() {
            app.run(Cmd::Check, &ui.ctx().clone());
        }
        if ui.button("📂").on_hover_text(tr("Open assets folder")).clicked() && dir.is_dir() {
            shell_open(&dir);
        }
    });
    let mut act: Option<(PathBuf, u8)> = None;
    let mut go = None;
    let mut clean = false;
    if let Some((_, r)) = &app.report {
        let t = trf("{0} broken links · {1} unused assets · {2} online", &[&r.broken.len(), &r.unused.len(), &r.remote.len()]);
        egui::CollapsingHeader::new(RichText::new(t).size(12.0)).default_open(true).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("rep").max_height(190.0).show(ui, |ui| {
                for l in &r.broken {
                    let t = format!("✖ {} ({}:{})", l.target, l.file.file_name().unwrap_or_default().to_string_lossy(), l.line);
                    if row(ui, ui.available_width(), &t, 0.0, false, p, p.caution).on_hover_text(l.file.display().to_string()).clicked() {
                        go = Some((l.file.clone(), l.line - 1));
                    }
                }
                for u in &r.unused {
                    let re = row(ui, ui.available_width(), &format!("◌ {}", u.file_name().unwrap_or_default().to_string_lossy()), 0.0, false, p, p.muted);
                    if re.clicked() {
                        act = Some((u.clone(), 5));
                    }
                }
            });
            let gk: Vec<_> = r.unused.iter().filter(|u| assets::is_image(u)).collect();
            if !gk.is_empty() && ui.button(trf("Move {0} unused assets to Recycle Bin", &[&gk.len()])).clicked() {
                clean = true;
            }
        });
    }
    ui.add(egui::TextEdit::singleline(&mut app.asset_filter).hint_text(tr("Filter…")).desired_width(f32::INFINITY));
    let f = app.asset_filter.to_lowercase();
    let list: Vec<PathBuf> = app.asset_list.1.iter().filter(|x| f.is_empty() || x.file_name().unwrap_or_default().to_string_lossy().to_lowercase().contains(&f)).cloned().collect();
    if list.is_empty() {
        ui.weak(tr("No images yet. Paste (Ctrl+V) or drag an image into the editor."));
    }
    let ctx = ui.ctx().clone();
    egui::ScrollArea::vertical().id_salt("assets").auto_shrink(false).show_rows(ui, 58.0, list.len(), |ui, r| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        for f in &list[r] {
            let (rect, re) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
            if re.hovered() {
                ui.painter().rect_filled(rect, 2.0, p.border.gamma_multiply(0.5));
            }
            let t = Rect::from_min_size(rect.min + vec2(3.0, 3.0), vec2(64.0, 52.0));
            ui.painter().rect_filled(t, 2.0, p.bg);
            let mut info = String::new();
            match app.images.file(&ctx, f, true) {
                Pic::Ready(x, o) => {
                    let s = x.size_vec2();
                    let k = (t.width() / s.x).min(t.height() / s.y).min(1.0);
                    ui.painter().image(x.id(), Rect::from_center_size(t.center(), s * k), Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    info = format!("{}×{}", o[0], o[1]);
                }
                Pic::Failed(_) => info = tr("unreadable").into(),
                Pic::Loading => {}
            }
            let pt = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
            pt.text(rect.min + vec2(74.0, 8.0), egui::Align2::LEFT_TOP, &n, egui::FontId::proportional(12.0), p.fg);
            let uses = app.report.as_ref().and_then(|r| r.1.uses.get(f)).map(|u| trf(" · {0} references", &[u])).unwrap_or_default();
            pt.text(rect.min + vec2(74.0, 27.0), egui::Align2::LEFT_TOP, format!("{info}{uses}"), egui::FontId::proportional(11.0), p.muted);
            if re.clicked() {
                act = Some((f.clone(), 8));
            }
            re.on_hover_text(format!("{n}\n{}", tr("Click to insert"))).context_menu(|ui| {
                for (t, k) in [(tr("Insert into document"), 8), (tr("Rename + update references…"), 3), (tr("Delete (to Recycle Bin)…"), 4), (tr("Open"), 10), (tr("Show in Explorer"), 5)] {
                    if w::item(ui, p, None, t, "", true) {
                        act = Some((f.clone(), k));
                    }
                }
            });
        }
    });
    if clean {
        if let Some((_, r)) = app.report.take() {
            let v: Vec<PathBuf> = r.unused.into_iter().filter(|u| assets::is_image(u)).collect();
            let n = v.len();
            match trash::delete_all(&v) {
                Ok(_) => app.say(trf("{0} assets moved to Recycle Bin", &[&n])),
                Err(e) => app.say(trf("Could not delete: {0}", &[&e])),
            }
            app.asset_list.0 = None;
            app.tree.refresh();
        }
    }
    if let Some((f, l)) = go {
        open_line(app, &f, l);
    }
    if let Some((f, k)) = act {
        match k {
            8 => app.insert_image_file(&f),
            3 => {
                let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
                app.modal = Some(Modal::Rename(f, n));
            }
            4 => app.modal = Some(Modal::Delete(f)),
            10 => shell_open(&f),
            _ => reveal(&f),
        }
    }
}

// ---------------- tampilan repositori

fn ago(t: Option<SystemTime>) -> String {
    let Some(s) = t.and_then(|t| t.elapsed().ok()).map(|d| d.as_secs()) else { return String::new() };
    match s {
        0..=59 => tr("just now").into(),
        60..=3599 => trf("{0} minutes ago", &[&(s / 60)]),
        3600..=86399 => trf("{0} hours ago", &[&(s / 3600)]),
        86400..=2591999 => trf("{0} days ago", &[&(s / 86400)]),
        2592000..=31535999 => trf("{0} months ago", &[&(s / 2592000)]),
        _ => trf("{0} years ago", &[&(s / 31536000)]),
    }
}
fn size(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1 << 20 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / (1 << 20) as f64)
    }
}

fn load_home(h: &mut Home) {
    if h.loaded.map(|t| t.elapsed() < Duration::from_secs(3)).unwrap_or(false) {
        return;
    }
    h.loaded = Some(Instant::now());
    h.entries = fs::read_dir(&h.dir)
        .map(|r| {
            r.flatten()
                .filter(|e| e.file_name() != ".git")
                .map(|e| {
                    let m = e.metadata().ok();
                    (e.path(), m.as_ref().map(|m| m.is_dir()).unwrap_or(false), m.as_ref().map(|m| m.len()).unwrap_or(0), m.and_then(|m| m.modified().ok()))
                })
                .collect()
        })
        .unwrap_or_default();
    h.entries.sort_by_key(|e| (!e.1, e.0.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()));
    h.readme = h.entries.iter().find(|e| !e.1 && e.0.file_name().map(|n| n.to_string_lossy().to_lowercase() == "readme.md").unwrap_or(false)).map(|e| e.0.clone());
    if let Some((t, ..)) = h.readme.as_ref().and_then(|r| textfile::load(r).ok()) {
        h.view.update(&t, assets::hash(t.as_bytes()) | 1);
    } else {
        h.view.update("", 1);
    }
}

pub fn home(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let p = theme::pal(app.st.dark);
    let ws = app.ws();
    let Some(mut h) = app.home.take() else { return };
    load_home(&mut h);
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, 0.0, p.bg);
    let mut nav: Option<PathBuf> = None;
    let mut open: Option<PathBuf> = None;
    let mut edit = None;
    let root = ws.clone().filter(|w| h.dir.starts_with(w)).unwrap_or(h.dir.clone());
    let has_readme = h.readme.is_some();
    // daftar berkas di atas, README di bawah
    let rows = h.entries.len() + (h.dir != root) as usize;
    let list_h = if has_readme { (rows as f32 * 30.0 + 78.0).min(rect.height() * 0.46) } else { rect.height() };
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(rect.min, vec2(rect.width(), list_h))));
    egui::ScrollArea::vertical().id_salt("homelist").auto_shrink(false).show(&mut c, |ui| {
        ui.add_space(12.0);
        let w = (ui.available_width() - 48.0).clamp(200.0, 900.0);
        let left = ((ui.available_width() - w) / 2.0).clamp(24.0, 60.0);
        ui.horizontal_top(|ui| {
            ui.add_space(left);
            ui.vertical(|ui| {
                ui.set_width(w);
                // remah roti
                ui.horizontal(|ui| {
                    let mut path = root.clone();
                    let n = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(root.display().to_string());
                    if ui.link(RichText::new(n).size(17.0).family(theme::fam(true, false))).clicked() {
                        nav = Some(path.clone());
                    }
                    if let Ok(r) = h.dir.strip_prefix(&root) {
                        for c in r.components() {
                            path.push(c);
                            ui.label(RichText::new("/").size(17.0).color(p.muted));
                            if ui.link(RichText::new(c.as_os_str().to_string_lossy()).size(17.0)).clicked() {
                                nav = Some(path.clone());
                            }
                        }
                    }
                });
                ui.add_space(8.0);
                Frame::new().stroke(Stroke::new(1.0, p.border)).corner_radius(6).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let line = |ui: &mut Ui, icon: &str, name: &str, a: &str, b: &str, first: bool| {
                        let (r, re) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                        if re.hovered() {
                            ui.painter().rect_filled(r, 0.0, p.zebra);
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if !first {
                            ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, p.border));
                        }
                        let f = egui::FontId::proportional(13.5);
                        ui.painter().text(egui::pos2(r.left() + 14.0, r.center().y), egui::Align2::LEFT_CENTER, icon, f.clone(), p.muted);
                        ui.painter().with_clip_rect(Rect::from_x_y_ranges(r.left()..=r.right() - 190.0, r.y_range()).intersect(ui.clip_rect())).text(egui::pos2(r.left() + 40.0, r.center().y), egui::Align2::LEFT_CENTER, name, f, if re.hovered() { p.link } else { p.fg });
                        let s = egui::FontId::proportional(12.0);
                        ui.painter().text(egui::pos2(r.right() - 14.0, r.center().y), egui::Align2::RIGHT_CENTER, b, s.clone(), p.muted);
                        ui.painter().text(egui::pos2(r.right() - 120.0, r.center().y), egui::Align2::RIGHT_CENTER, a, s, p.muted);
                        re
                    };
                    let mut first = true;
                    if h.dir != root {
                        if line(ui, "📁", "..", "", "", true).clicked() {
                            nav = h.dir.parent().map(|x| x.into());
                        }
                        first = false;
                    }
                    for (f, d, n, t) in &h.entries {
                        let nm = f.file_name().unwrap_or_default().to_string_lossy();
                        if line(ui, file_icon(f, *d), &nm, &if *d { String::new() } else { size(*n) }, &ago(*t), first).clicked() {
                            if *d {
                                nav = Some(f.clone());
                            } else {
                                open = Some(f.clone());
                            }
                        }
                        first = false;
                    }
                    if h.entries.is_empty() {
                        ui.weak(format!("   {}", tr("Empty folder")));
                    }
                });
                if !has_readme {
                    ui.add_space(12.0);
                    if ui.button(tr("Create README.md")).clicked() {
                        edit = Some(h.dir.join("README.md"));
                    }
                }
            });
        });
    });
    let mut acts = vec![];
    if let Some(r) = &h.readme {
        let rr = Rect::from_min_max(egui::pos2(rect.left(), rect.top() + list_h), rect.max);
        ui.painter().hline(rr.x_range(), rr.top(), Stroke::new(1.0, p.border));
        let hd = Rect::from_min_size(rr.min, vec2(rr.width(), 28.0));
        ui.painter().rect_filled(hd, 0.0, p.zebra);
        ui.painter().text(hd.left_center() + vec2(28.0, 0.0), egui::Align2::LEFT_CENTER, "📖 README.md", egui::FontId::proportional(13.0), p.fg);
        if ui.put(Rect::from_min_size(egui::pos2(hd.right() - 80.0, hd.top() + 3.0), vec2(68.0, 22.0)), egui::Button::new(tr("Edit"))).clicked() {
            edit = Some(r.clone());
        }
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rr.with_min_y(hd.bottom())));
        let mut cx = Ctx { images: &mut app.images, dark: app.st.dark, size: app.st.size + 1.0, doc_dir: h.dir.clone(), root, live: false, acts: vec![], caret: None, rich: None, src: String::new() };
        h.view.ui(&mut c, &mut cx, Id::unique(("home", &h.dir)), None);
        acts = cx.acts;
    }
    app.home = Some(h);
    ui.advance_cursor_after_rect(rect);
    for a in acts {
        app.act(a, true, &ctx);
    }
    if let Some(n) = nav {
        app.set_home(&n);
    }
    if let Some(f) = open {
        if app.open(&f) && !app.home_active && assets::is_markdown(&f) {
            app.docs[app.active].mode = if app.st.mode == Mode::Source { Mode::Split } else { app.st.mode };
        }
    }
    if let Some(f) = edit {
        if !f.exists() {
            let n = f.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let _ = fs::write(&f, format!("# {n}\n"));
        }
        app.open(&f);
    }
}
