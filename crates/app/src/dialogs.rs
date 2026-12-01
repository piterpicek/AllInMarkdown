//! Semua dialog.
use crate::{
    app::{commands, App, Cmd, ConvertDlg, Modal},
    panels::{self, project_root},
    store::Mode,
    theme, ui,
};
use aim_core::{
    assets,
    i18n::{self, tr, trf},
    platform as win, repo,
};
use eframe::egui::{self, vec2, Key, Label, Rect, RichText, Sense, Ui};
use std::{fs, path::PathBuf, sync::atomic::Ordering, time::Instant};

/// Hasil dialog: Some(indeks tombol) atau tetap terbuka.
enum R {
    Keep,
    Cancel,
    Ok,
    Alt,
}

fn edit(ui: &mut Ui, s: &mut String, hint: &str) -> egui::Response {
    let r = ui.add(egui::TextEdit::singleline(s).desired_width(f32::INFINITY).hint_text(hint));
    // fokus sekali saat dibuka
    let id = ui.scope_id().with("focused-once");
    if !ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        ui.data_mut(|d| d.insert_temp(id, true));
        r.request_focus();
    }
    r
}

pub fn modal(app: &mut App, ctx: &egui::Context) {
    let Some(m) = app.modal.take() else { return };
    let enter = ctx.input(|i| i.key_pressed(Key::Enter));
    let dark = app.st.dark;
    let p = theme::pal(dark);
    let pick = |b: Option<usize>, close: bool, enter: bool| match b {
        Some(0) => R::Ok,
        Some(1) => R::Cancel,
        Some(_) => R::Alt,
        None if enter => R::Ok,
        None if close => R::Cancel,
        None => R::Keep,
    };
    match m {
        Modal::CloseTab(uid) => {
            let Some(i) = app.docs.iter().position(|d| d.uid == uid) else { return };
            let n = app.docs[i].name.clone();
            let (b, c) = ui::dialog(ctx, dark, "close", tr("Save changes?"), 400.0, |ui| {
                ui.label(trf("\"{0}\" has unsaved changes.", &[&n]));
                ui::buttons(ui, &[tr("Save"), tr("Don't save"), tr("Cancel")])
            });
            match b {
                Some(0) => {
                    if app.save_at(i, false) {
                        app.close_at(i, true);
                    }
                }
                Some(1) => app.close_at(i, true),
                Some(_) => {}
                None if c => {}
                None => app.modal = Some(Modal::CloseTab(uid)),
            }
        }
        Modal::Goto(mut s) => {
            let (b, c) = ui::dialog(ctx, dark, "goto", tr("Go to line"), 280.0, |ui| {
                edit(ui, &mut s, "1");
                ui::buttons(ui, &[tr("Go"), tr("Cancel")])
            });
            match pick(b, c, enter) {
                R::Ok => {
                    if let Ok(n) = s.trim().parse::<usize>() {
                        app.jump_line(n.saturating_sub(1));
                    }
                }
                R::Keep => app.modal = Some(Modal::Goto(s)),
                _ => {}
            }
        }
        Modal::ReplaceFiles(n) => {
            let (b, c) = ui::dialog(ctx, dark, "replfiles", tr("Replace in files"), 420.0, |ui| {
                ui.label(trf("Replace \"{0}\" with \"{1}\" on {2} lines?", &[&app.search.q, &app.search.with, &n]));
                ui.weak(tr("Files that are not open are changed on disk and cannot be undone here."));
                ui::buttons(ui, &[tr("Replace all"), tr("Cancel")])
            });
            match pick(b, c, false) {
                R::Ok => app.replace_in_files(),
                R::Keep => app.modal = Some(Modal::ReplaceFiles(n)),
                _ => {}
            }
        }
        Modal::Link(mut u) => {
            let (b, c) = ui::dialog(ctx, dark, "link", tr("Link"), 400.0, |ui| {
                edit(ui, &mut u, "https://");
                ui.weak(tr("Leave empty to remove the link."));
                ui::buttons(ui, &[tr("OK"), tr("Cancel")])
            });
            match pick(b, c, enter) {
                R::Ok => {
                    if let Some(d) = app.doc() {
                        d.rich_link(&u);
                        d.rich.focus = true;
                    }
                }
                R::Keep => app.modal = Some(Modal::Link(u)),
                _ => {}
            }
        }
        Modal::Palette(mut q, mut sel) => {
            let all = commands();
            let (up, dn) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
            let mut run = None;
            let (_, c) = ui::dialog(ctx, dark, "palette", tr("Command palette"), 460.0, |ui| {
                if edit(ui, &mut q, tr("Type a command…")).changed() {
                    sel = 0;
                }
                let low = q.to_lowercase();
                // cocokkan nama terjemahan maupun nama Inggris
                let list: Vec<_> = all.iter().filter(|x| x.0 != Cmd::Palette && low.split_whitespace().all(|w| tr(x.1).to_lowercase().contains(w) || x.1.to_lowercase().contains(w))).collect();
                if dn {
                    sel += 1;
                }
                if up {
                    sel = sel.saturating_sub(1);
                }
                sel = sel.min(list.len().saturating_sub(1));
                egui::Frame::new().fill(p.bg).stroke(egui::Stroke::new(1.0, p.border)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical().max_height(300.0).min_scrolled_height(300.0).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (i, x) in list.iter().enumerate() {
                            let (r, re) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                            if i == sel || re.hovered() {
                                ui.painter().rect_filled(r, 0.0, if i == sel { p.menu_hl } else { p.zebra });
                            }
                            let f = egui::FontId::proportional(13.0);
                            ui.painter().text(r.left_center() + vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, tr(x.1), f.clone(), p.fg);
                            if let Some(s) = &x.2 {
                                ui.painter().text(r.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, ui.ctx().format_shortcut(s), f, p.muted);
                            }
                            if i == sel && (up || dn) {
                                re.scroll_to_me(None);
                            }
                            if re.clicked() || (enter && i == sel) {
                                run = Some(x.0);
                            }
                        }
                    });
                });
            });
            if let Some(x) = run {
                app.run(x, ctx);
            } else if !c {
                app.modal = Some(Modal::Palette(q, sel));
            }
        }
        Modal::Table(mut r, mut k) => {
            let mut ok = false;
            let (b, c) = ui::dialog(ctx, dark, "table", tr("Insert table"), 264.0, |ui| {
                let (rect, re) = ui.allocate_exact_size(vec2(240.0, 192.0), Sense::click());
                if let Some(q) = re.hover_pos() {
                    k = (((q.x - rect.left()) / 24.0) as usize + 1).clamp(1, 10);
                    r = (((q.y - rect.top()) / 24.0) as usize + 1).clamp(1, 8);
                }
                for y in 0..8 {
                    for x in 0..10 {
                        let b = Rect::from_min_size(rect.min + vec2(x as f32 * 24.0, y as f32 * 24.0), vec2(21.0, 21.0));
                        ui.painter().rect(b, 0.0, if x < k && y < r { p.menu_hl } else { p.bg }, egui::Stroke::new(1.0, p.frame), egui::StrokeKind::Inside);
                    }
                }
                ui.label(trf("{0} columns × {1} rows", &[&k, &r]));
                ok = re.clicked();
                ui::buttons(ui, &[tr("OK"), tr("Cancel")])
            });
            match pick(b, c, enter || ok) {
                R::Ok => app.insert_table(r, k),
                R::Keep => app.modal = Some(Modal::Table(r, k)),
                _ => {}
            }
        }
        Modal::Rename(f, mut n) => {
            let root = project_root(app).filter(|r| f.starts_with(r));
            let (b, c) = ui::dialog(ctx, dark, "rename", tr("Rename"), 400.0, |ui| {
                edit(ui, &mut n, "");
                if f.is_file() && root.is_some() {
                    ui.weak(tr("References in all project Markdown files are updated."));
                }
                ui::buttons(ui, &[tr("Rename"), tr("Cancel")])
            });
            match pick(b, c, enter) {
                R::Ok if n.trim().is_empty() || n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) => {
                    app.say(tr("Invalid name"));
                    app.modal = Some(Modal::Rename(f, n));
                }
                R::Ok => rename(app, root, f, n.trim()),
                R::Keep => app.modal = Some(Modal::Rename(f, n)),
                _ => {}
            }
        }
        Modal::NewFile(d, mut n, dir) => {
            let (b, c) = ui::dialog(ctx, dark, "newfile", if dir { tr("New folder") } else { tr("New document") }, 400.0, |ui| {
                ui.add(Label::new(RichText::new(d.display().to_string()).weak()).truncate());
                edit(ui, &mut n, "");
                ui::buttons(ui, &[tr("Create"), tr("Cancel")])
            });
            match pick(b, c, enter) {
                R::Ok if n.trim().is_empty() || n.contains(['\\', ':', '*', '?', '"', '<', '>', '|']) => {
                    app.say(tr("Invalid name"));
                    app.modal = Some(Modal::NewFile(d, n, dir));
                }
                R::Ok => {
                    let mut f = d.join(n.trim());
                    if !dir && f.extension().is_none() {
                        f.set_extension("md");
                    }
                    let r = if f.exists() {
                        Err(std::io::Error::other(tr("already exists")))
                    } else if dir {
                        fs::create_dir_all(&f)
                    } else {
                        let t = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                        f.parent().map(fs::create_dir_all).unwrap_or(Ok(())).and_then(|_| fs::write(&f, if assets::is_markdown(&f) { format!("# {t}\n\n") } else { String::new() }))
                    };
                    match r {
                        Ok(_) => {
                            app.tree.refresh();
                            app.tree.expand(d);
                            if !dir {
                                app.open(&f);
                            }
                        }
                        Err(e) => app.say(trf("Failed: {0}", &[&e])),
                    }
                }
                R::Keep => app.modal = Some(Modal::NewFile(d, n, dir)),
                _ => {}
            }
        }
        Modal::Delete(f) => {
            let (b, c) = ui::dialog(ctx, dark, "delete", tr("Delete?"), 400.0, |ui| {
                ui.label(trf("Move \"{0}\" to the trash?", &[&f.file_name().unwrap_or_default().to_string_lossy()]));
                ui::buttons(ui, &[tr("Delete"), tr("Cancel")])
            });
            match pick(b, c, false) {
                R::Ok => {
                    match trash::delete(&f) {
                        Ok(_) => app.say(tr("Moved to trash")),
                        Err(e) => app.say(trf("Could not delete: {0}", &[&e])),
                    }
                    app.tree.refresh();
                    app.asset_list.0 = None;
                }
                R::Keep => app.modal = Some(Modal::Delete(f)),
                _ => {}
            }
        }
        Modal::Scaffold(d, mut n) => {
            let (b, c) = ui::dialog(ctx, dark, "scaffold", tr("Create repository structure"), 400.0, |ui| {
                ui.add(Label::new(RichText::new(d.display().to_string()).weak()).truncate());
                ui.label(tr("Project name"));
                edit(ui, &mut n, "");
                ui.label(RichText::new("README.md\n.gitignore\n.gitattributes\ndocs/README.md\nassets/").monospace());
                ui.weak(tr("Existing files are not overwritten."));
                ui::buttons(ui, &[tr("Create"), tr("Cancel")])
            });
            match pick(b, c, enter) {
                R::Ok => match repo::scaffold(&d, n.trim()) {
                    Ok(v) => {
                        app.open_dir(&d);
                        app.say(trf("{0} files created", &[&v.len()]));
                    }
                    Err(e) => app.say(trf("Failed: {0}", &[&e])),
                },
                R::Keep => app.modal = Some(Modal::Scaffold(d, n)),
                _ => {}
            }
        }
        Modal::About => {
            let (b, c) = ui::dialog(ctx, dark, "about", tr("About"), 380.0, |ui| {
                ui.label(RichText::new("AllInMarkdown").size(20.0).family(theme::fam(true, false)));
                ui.label(trf("Version {0}", &[&env!("CARGO_PKG_VERSION")]));
                ui.label(tr("Native Markdown reader and editor (Rust + egui), 100% offline."));
                ui.add_space(4.0);
                ui.label(RichText::new(tr("Idea and development: Pandu Studio")).family(theme::fam(true, false)));
                ui.label("© 2026 Pandu Studio");
                ui.label("GitHub: piterpicek");
                ui.add_space(4.0);
                ui.weak(tr("Application data:"));
                ui.weak(crate::store::dir().display().to_string());
                ui::buttons(ui, &[tr("OK")])
            });
            if b.is_none() && !c && !enter {
                app.modal = Some(Modal::About);
            }
        }
        Modal::Assoc => {
            if !default_app(app, ctx) {
                app.modal = Some(Modal::Assoc);
            }
        }
        Modal::Prefs => {
            if !prefs(app, ctx) {
                app.modal = Some(Modal::Prefs);
            }
        }
        Modal::Convert(mut d) => {
            let (b, c) = convert_ui(ctx, dark, &mut d);
            match pick(b, c, false) {
                R::Ok => {
                    if let Err(e) = app.start_convert(&d, ctx) {
                        d.err = e;
                        app.modal = Some(Modal::Convert(d));
                    }
                }
                R::Keep => app.modal = Some(Modal::Convert(d)),
                _ => {}
            }
        }
    }
}

fn rename(app: &mut App, root: Option<PathBuf>, f: PathBuf, n: &str) {
    let to = f.with_file_name(n);
    // simpan dulu agar rujukan di dokumen terbuka ikut diperbarui
    for d in &mut app.docs {
        if d.path.is_some() && d.buf.dirty() && !d.conflict && f.is_file() {
            let _ = d.save();
        }
    }
    let r = match (&root, f.is_file()) {
        (Some(r), true) => assets::rename_with_refs(r, &f, &to).map(|v| v.len()),
        _ if to.exists() => Err(std::io::Error::other(tr("the name is already used"))),
        _ => fs::rename(&f, &to).map(|_| 0),
    };
    match r {
        Ok(k) => {
            for d in &mut app.docs {
                if let Some(q) = d.path.clone() {
                    if q == f {
                        d.path = Some(to.clone());
                        d.name = n.into();
                        d.mtime = crate::doc::mtime(&to);
                    } else if let Ok(rel) = q.strip_prefix(&f) {
                        d.path = Some(to.join(rel));
                    }
                }
                d.check_disk();
            }
            app.images.clear();
            app.say(trf("Renamed, {0} documents updated", &[&k]));
        }
        Err(e) => app.say(trf("Failed: {0}", &[&e])),
    }
    app.tree.refresh();
    app.asset_list.0 = None;
}

/// Status dan pemasangan aplikasi bawaan .md. true = tutup.
fn default_app(app: &mut App, ctx: &egui::Context) -> bool {
    app.assoc.poll();
    ctx.request_repaint_after(std::time::Duration::from_millis(1600));
    let dark = app.st.dark;
    let p = theme::pal(dark);
    let exe = std::env::current_exe().unwrap_or_default();
    let mine = app.assoc.registered.as_ref().map(|r| win::same_file(r, &exe)).unwrap_or(false);
    let other = app.assoc.registered.clone().filter(|_| !mine);
    let mut act = 0;
    let (b, c) = ui::dialog(ctx, dark, "assoc", tr("Default app for Markdown"), 500.0, |ui| {
        ui::group(ui, p, tr("Status"), |ui| {
            let mark = |ui: &mut Ui, ok: bool, t: String| {
                ui.horizontal(|ui| {
                    ui.colored_label(if ok { p.tip } else { p.caution }, if ok { "✔" } else { "✖" });
                    ui.label(t);
                });
            };
            mark(ui, mine, if mine { tr("Registered with the system").into() } else if other.is_some() { tr("Registered from another location").into() } else { tr("Not registered with the system").into() });
            if let Some(o) = &other {
                ui.add(Label::new(RichText::new(o.display().to_string()).weak()).truncate());
            }
            if win::OS != win::Os::Mac {
            egui::Grid::new("exts").num_columns(3).spacing(vec2(14.0, 5.0)).show(ui, |ui| {
                for (e, n, me) in &app.assoc.exts {
                    ui.colored_label(if *me { p.tip } else { p.muted }, if *me { "✔" } else { "—" });
                    ui.label(RichText::new(*e).monospace());
                    ui.label(n.clone().unwrap_or_else(|| tr("no default app").into()));
                    ui.end_row();
                }
            });
            }
        });
        ui::group(ui, p, tr("Install"), |ui| {
            match win::OS {
                win::Os::Windows => {
                    ui.label(tr("Step 1: register AllInMarkdown for this Windows user (no administrator needed)."));
                }
                win::Os::Linux => {
                    ui.label(tr("Sets AllInMarkdown as the default app for Markdown files of this user."));
                }
                win::Os::Mac => {
                    ui.label(tr("In Finder: select a .md file, File > Get Info > Open with > AllInMarkdown > Change All."));
                }
            }
            ui.horizontal(|ui| {
                if win::OS == win::Os::Linux {
                    if ui.button(tr("Set as default…")).clicked() {
                        act = 1;
                    }
                } else if ui.button(if mine { tr("Repair registration") } else { tr("Register") }).clicked() {
                    act = 1;
                }
                if win::OS == win::Os::Windows && app.assoc.registered.is_some() && ui.button(tr("Remove registration")).clicked() {
                    act = 2;
                }
                if win::OS == win::Os::Mac && ui.button(tr("Show a .md file in Finder")).clicked() {
                    act = 4;
                }
            });
            if win::OS == win::Os::Windows {
                ui.add_space(4.0);
                ui.label(tr("Step 2: Windows 11 only lets you choose the default app yourself. Use either way:"));
                ui.horizontal(|ui| {
                    if ui.add_enabled(mine, egui::Button::new(tr("Windows Settings…"))).on_hover_text(tr("Opens Default apps > AllInMarkdown; choose .md there")).clicked() {
                        act = 3;
                    }
                    if ui.add_enabled(mine, egui::Button::new(tr("Open with…"))).on_hover_text(tr("Choose AllInMarkdown, then Always")).clicked() {
                        act = 4;
                    }
                });
            }
        });
        ui.checkbox(&mut app.st.check_default, tr("Check at startup"));
        ui::buttons(ui, &[tr("Close")])
    });
    let ok = match act {
        1 => win::register(&exe),
        2 => win::unregister(),
        3 => win::open_default_apps(),
        4 => win::open_with(".md"),
        _ => true,
    };
    if act > 0 {
        app.assoc.at = None;
        if !ok {
            app.say(tr("Could not change the registry"));
        }
    }
    if app.assoc.exts.first().map(|e| e.2).unwrap_or(false) {
        app.ask_default = false;
    }
    b.is_some() || c
}

/// Preferensi; perubahan langsung berlaku. true = tutup.
fn prefs(app: &mut App, ctx: &egui::Context) -> bool {
    let p = theme::pal(app.st.dark);
    let dark = app.st.dark;
    let mut lang = None;
    let mut open = false;
    let mut assoc = false;
    let (b, c) = ui::dialog(ctx, dark, "prefs", tr("Preferences"), 430.0, |ui| {
        let row = |ui: &mut Ui, t: &str, f: &mut dyn FnMut(&mut Ui)| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(130.0, 24.0), Sense::hover());
                ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, t, egui::FontId::proportional(13.0), p.fg);
                f(ui);
            });
        };
        ui::group(ui, p, tr("General"), |ui| {
            row(ui, tr("Language"), &mut |ui| {
                let cur = app.langs.iter().find(|l| l.0 == app.st.lang).map(|l| l.1.clone()).unwrap_or(app.st.lang.clone());
                egui::ComboBox::from_id_salt("lang").width(190.0).selected_text(cur).show_ui(ui, |ui| {
                    for (code, name) in &app.langs {
                        if ui.selectable_label(app.st.lang == *code, name).clicked() {
                            lang = Some(code.clone());
                        }
                    }
                });
            });
            row(ui, "", &mut |ui| {
                if ui.button(tr("Open translation folder")).clicked() {
                    open = true;
                }
            });
            row(ui, tr("Default view"), &mut |ui| {
                let cur = Mode::ALL.iter().find(|m| m.0 == app.st.mode).map(|m| tr(m.1)).unwrap_or_default();
                egui::ComboBox::from_id_salt("mode").width(190.0).selected_text(cur).show_ui(ui, |ui| {
                    for (m, n) in Mode::ALL {
                        ui.selectable_value(&mut app.st.mode, m, tr(n));
                    }
                });
            });
            ui.weak(tr("View for new and opened documents"));
            ui.checkbox(&mut app.st.autosave, tr("Autosave"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut app.st.check_default, tr("Check the default .md app at startup"));
                if ui.button(tr("Set…")).clicked() {
                    assoc = true;
                }
            });
            ui.checkbox(&mut app.st.sidebar, tr("Show side panel"));
        });
        ui::group(ui, p, tr("Appearance"), |ui| {
            row(ui, tr("Theme"), &mut |ui| {
                ui.radio_value(&mut app.st.dark, false, tr("Light"));
                ui.radio_value(&mut app.st.dark, true, tr("Dark"));
            });
            for (t, list, k) in [(tr("Reading font"), &crate::fonts::READ[..], 0), (tr("Editor font"), &crate::fonts::MONO[..], 1)] {
                row(ui, t, &mut |ui| {
                    let cur = if k == 0 { app.st.font_read.clone() } else { app.st.font_mono.clone() };
                    egui::ComboBox::from_id_salt(("font", k)).width(190.0).selected_text(crate::fonts::READ.iter().chain(&crate::fonts::MONO).find(|x| x.name == cur).map(|x| crate::fonts::label(x.name)).unwrap_or(cur.as_str())).show_ui(ui, |ui| {
                        for n in crate::fonts::installed(list) {
                            let label = match crate::fonts::label(n) {
                                "Courier New" => "Courier New (Notepad++)".to_string(),
                                "Consolas" => "Consolas (VS Code)".into(),
                                x => x.to_string(),
                            };
                            if ui.selectable_label(cur == n, label).clicked() {
                                if k == 0 { app.st.font_read = n.into() } else { app.st.font_mono = n.into() }
                                let a = theme::install_fonts(ui.ctx(), &app.st.font_read, &app.st.font_mono);
                                if let Ok(mut m) = app.main_asc.write() {
                                    *m = a;
                                }
                            }
                        }
                    });
                });
            }
            row(ui, tr("Text size"), &mut |ui| {
                ui.add(egui::DragValue::new(&mut app.st.size).range(8.0..=40.0).speed(0.2).max_decimals(0));
                if ui.button("−").clicked() {
                    app.st.size = (app.st.size - 1.0).max(8.0);
                }
                if ui.button("+").clicked() {
                    app.st.size = (app.st.size + 1.0).min(40.0);
                }
            });
        });
        ui::group(ui, p, tr("Editor"), |ui| {
            ui.checkbox(&mut app.st.wrap, tr("Word wrap"));
            ui.checkbox(&mut app.st.numbers, tr("Line numbers"));
            ui.checkbox(&mut app.st.whitespace, tr("Show whitespace"));
            ui.checkbox(&mut app.st.guides, tr("Indent guides"));
        });
        ui::buttons(ui, &[tr("Close")])
    });
    if let Some(l) = lang {
        app.set_lang(&l);
    }
    if open {
        app.open_lang_dir();
    }
    if assoc {
        app.run(Cmd::Assoc, ctx);
        return true;
    }
    b.is_some() || c
}

fn convert_ui(ctx: &egui::Context, dark: bool, d: &mut ConvertDlg) -> (Option<usize>, bool) {
    let p = theme::pal(dark);
    ui::dialog(ctx, dark, "convert", tr("Convert PDF to Markdown"), 520.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(trf("{0} files", &[&d.files.len()]));
            if ui.button(tr("Add…")).clicked() {
                for f in rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files().unwrap_or_default() {
                    if !d.files.contains(&f) {
                        d.files.push(f);
                    }
                }
            }
        });
        let mut rm = None;
        egui::Frame::new().fill(p.bg).stroke(egui::Stroke::new(1.0, p.border)).inner_margin(4).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().max_height(96.0).show(ui, |ui| {
                for (i, f) in d.files.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new("✕").frame(false)).clicked() {
                            rm = Some(i);
                        }
                        ui.add(Label::new(f.file_name().unwrap_or_default().to_string_lossy()).truncate()).on_hover_text(f.display().to_string());
                    });
                }
            });
        });
        if let Some(i) = rm {
            d.files.remove(i);
        }
        egui::Grid::new("convopt").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
            ui.label(tr("Target folder"));
            ui.horizontal(|ui| {
                if ui.button(tr("Browse…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_directory(&d.out).pick_folder() {
                        d.out = p;
                    }
                }
                ui.add(Label::new(d.out.display().to_string()).truncate());
            });
            ui.end_row();
            ui.label(tr("Pages"));
            ui.add(egui::TextEdit::singleline(&mut d.pages).desired_width(200.0).hint_text(tr("all, or 1-3, 7")));
            ui.end_row();
            ui.label(tr("Password"));
            ui.add(egui::TextEdit::singleline(&mut d.password).desired_width(200.0).password(true).hint_text(tr("if the PDF is locked")));
            ui.end_row();
        });
        let root = if d.out.starts_with(&d.root) && !d.root.as_os_str().is_empty() { &d.root } else { &d.out };
        ui.add(Label::new(RichText::new(trf("Images: {0}", &[&root.join(assets::DIR).display()])).weak()).truncate());
        ui.checkbox(&mut d.opt.images, tr("Extract original images from the PDF into assets"));
        ui.checkbox(&mut d.opt.drop_headers, tr("Remove repeated headers, footers and page numbers"));
        ui.checkbox(&mut d.opt.page_breaks, tr("Add a rule between pages"));
        ui.checkbox(&mut d.open_after, tr("Open the result in the editor"));
        if !d.err.is_empty() {
            ui.colored_label(p.caution, &d.err);
        }
        ui::buttons(ui, &[tr("Convert"), tr("Cancel")])
    })
}

pub fn convert_window(app: &mut App, ctx: &egui::Context) {
    let Some(c) = &mut app.conv else { return };
    let mut close = false;
    let mut show = None;
    let dark = app.st.dark;
    let p = theme::pal(dark);
    let x = ui::tool_window(ctx, dark, "conv", tr("Convert PDF to Markdown"), 380.0, |ui| {
        if !c.done {
            let (f, k, n) = c.cur;
            ui.add(Label::new(format!("{} ({}/{})", c.files[f].file_name().unwrap_or_default().to_string_lossy(), f + 1, c.files.len())).truncate());
            ui.add(egui::ProgressBar::new(k as f32 / n.max(1) as f32).corner_radius(0).text(trf("page {0}/{1}", &[&k, &n])));
        }
        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            for (f, r) in c.files.iter().zip(&c.results) {
                let n = f.file_name().unwrap_or_default().to_string_lossy();
                match r {
                    Some(Ok(d)) => {
                        if ui.link(trf("✔ {0} — {1} new images", &[&d.md.file_name().unwrap_or_default().to_string_lossy(), &d.images])).clicked() {
                            show = Some(d.md.clone());
                        }
                        for w in &d.warnings {
                            ui.colored_label(p.warning, format!("   ⚠ {w}"));
                        }
                    }
                    Some(Err(e)) => {
                        ui.colored_label(p.caution, format!("✖ {n}: {e}"));
                    }
                    None => {}
                }
            }
        });
        if ui::buttons(ui, &[if c.done { tr("Close") } else { tr("Cancel") }]).is_some() {
            close = true;
        }
    });
    if close || x {
        if c.done {
            app.conv = None;
        } else {
            c.cancel.store(true, Ordering::Relaxed);
        }
    }
    if let Some(m) = show {
        app.open(&m);
    }
}

impl App {
    pub fn set_lang(&mut self, code: &str) {
        let dirs = i18n::dirs(&crate::store::dir());
        let ok = i18n::load(&dirs, code);
        self.st.lang = code.into();
        if !ok && code != "en" {
            self.say(tr("The language file was not found; English is used."));
        }
    }
    pub fn open_lang_dir(&mut self) {
        let dirs = i18n::dirs(&crate::store::dir());
        let d = dirs.iter().find(|d| d.is_dir()).or(dirs.last()).cloned();
        if let Some(d) = d {
            let _ = fs::create_dir_all(&d);
            panels::shell_open(&d);
        }
    }
    pub fn insert_table(&mut self, r: usize, k: usize) {
        let t = crate::ops::table(r, k);
        if let Some(d) = self.doc() {
            if d.mode == Mode::Editor && d.live.is_none() {
                if !d.rich.active() {
                    let e = d.buf.text().trim_end().len();
                    d.rich_virt(e, "");
                }
                d.rich_block(&mut |d| crate::ops::insert_block(&mut d.buf, &t));
                d.rich.focus = true;
                return;
            }
            if let Some(l) = &mut d.live {
                l.text = if l.text.trim().is_empty() { t } else { format!("{}\n\n{t}", l.text) };
                d.live_apply();
            } else {
                crate::ops::insert_block(&mut d.buf, &t);
                d.ed.reveal = true;
                d.ed.want_focus = true;
            }
            d.edited = Instant::now();
        }
    }
}
