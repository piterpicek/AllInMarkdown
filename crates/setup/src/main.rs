//! Installer AllInMarkdown.
//!
//! Tanpa argumen: wizard. `--silent [--dir X] [--desktop] [--no-start-menu] [--assoc] [--lang id]`
//! memasang tanpa tampilan; `--uninstall [--silent] [--wipe-data]` menghapus.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod install;
#[path = "../../app/src/fonts.rs"]
#[allow(dead_code)]
mod fonts;
#[path = "../../app/src/theme.rs"]
#[allow(dead_code)]
mod theme;
#[path = "../../app/src/ui.rs"]
#[allow(dead_code)]
mod ui;

use aim_core::i18n::{self, tr, trf};
use eframe::egui::{self, RichText};
use install::Plan;
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver},
};

enum Msg {
    Step(f32, String),
    End(Result<Vec<String>, String>),
}

enum Page {
    Options,
    Work(f32, String, Receiver<Msg>),
    Finish(Result<Vec<String>, String>),
}

struct Wizard {
    plan: Plan,
    dir: String,
    page: Page,
    uninstall: Option<PathBuf>,
    wipe: bool,
    launch: bool,
    err: String,
    themed: bool,
    upgrade: bool,
}

fn set_lang(code: &str) {
    let items = install::payload().unwrap_or_default();
    let name = format!("translate/{code}.json");
    match items.iter().find(|i| i.name == name) {
        Some(i) => {
            i18n::load_bytes(&i.data);
        }
        None => {
            i18n::load(&[], "");
        }
    }
}

fn main() -> eframe::Result {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| a.iter().any(|x| x == f);
    let val = |f: &str| a.iter().position(|x| x == f).and_then(|i| a.get(i + 1)).cloned();
    let un = has("--uninstall");
    let mut uninstall = None;
    if un {
        let dir = val("--from").map(PathBuf::from).or_else(install::installed).or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf()))).unwrap_or_default();
        // uninstall.exe tidak bisa menghapus dirinya: jalankan salinan dari folder sementara
        if let Ok(me) = std::env::current_exe() {
            if me.parent().map(|p| aim_core::win::same_file(p, &dir)).unwrap_or(false) {
                let t = std::env::temp_dir().join(format!("AllInMarkdown-uninstall-{}.exe", std::process::id()));
                if std::fs::copy(&me, &t).is_ok() {
                    let mut c = std::process::Command::new(&t);
                    c.args(&a).arg("--from").arg(&dir).current_dir(std::env::temp_dir());
                    if c.spawn().is_ok() {
                        return Ok(());
                    }
                }
            }
        }
        uninstall = Some(dir);
    }
    let lang = val("--lang").unwrap_or_else(|| "en".into());
    let upgrade = install::installed();
    let links = upgrade.as_deref().map(install::read_links);
    // pembaruan: ikuti shortcut yang sudah ada
    let had = |d: Option<PathBuf>| links.as_ref().map(|l| d.map(|d| l.iter().any(|x| x.starts_with(&d) && x.exists())).unwrap_or(false));
    let desk = had(install::desktop_dir()).unwrap_or(true);
    let start = had(Some(install::start_menu_dir())).unwrap_or(true);
    let plan = Plan { dir: val("--dir").map(PathBuf::from).unwrap_or_else(install::default_dir), start_menu: !has("--no-start-menu") && (start || has("--silent")), desktop: has("--desktop") || (!has("--silent") && desk), assoc: has("--assoc") || !has("--silent"), lang };
    if has("--silent") {
        let r = match &uninstall {
            Some(d) => {
                install::uninstall(d, has("--wipe-data"), &mut |_, _| {})
            }
            None => install::install(&plan, &mut |_, _| {}),
        };
        match r {
            Ok(w) => {
                w.iter().for_each(|w| eprintln!("{w}"));
                std::process::exit(0)
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
    }
    // bahasa dari pengaturan yang sudah ada
    let cur = std::fs::read_to_string(install::data_dir().join("settings.json")).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v| v["lang"].as_str().map(String::from));
    let mut plan = plan;
    if let Some(l) = cur {
        plan.lang = l;
    }
    set_lang(&plan.lang);
    let icon = image::load_from_memory(include_bytes!("../../app/icon64.png"))
        .map(|i| {
            let i = i.to_rgba8();
            egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
        })
        .unwrap_or_default();
    let opt = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("AllInMarkdown Setup").with_inner_size([540.0, 430.0]).with_resizable(false).with_maximize_button(false).with_icon(icon),
        centered: true,
        multisampling: 0,
        depth_buffer: 0,
        persist_window: false,
        ..Default::default()
    };
    let w = Wizard { dir: plan.dir.display().to_string(), upgrade: upgrade.is_some(), plan, page: Page::Options, uninstall, wipe: false, launch: true, err: String::new(), themed: false };
    eframe::run_native("AllInMarkdown Setup", opt, Box::new(move |cc| {
        theme::install_fonts(&cc.egui_ctx, "", "");
        Ok(Box::new(w))
    }))
}

impl Wizard {
    fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let (plan, un, wipe, ctx) = (self.plan.clone(), self.uninstall.clone(), self.wipe, ctx.clone());
        std::thread::spawn(move || {
            let mut step = |f: f32, t: &str| {
                let _ = tx.send(Msg::Step(f, t.to_string()));
                ctx.request_repaint();
            };
            let r = match un {
                Some(d) => install::uninstall(&d, wipe, &mut step),
                None => install::install(&plan, &mut step),
            };
            let _ = tx.send(Msg::End(r));
            ctx.request_repaint();
        });
        self.page = Page::Work(0.0, String::new(), rx);
    }
}

impl eframe::App for Wizard {
    fn ui(&mut self, ui: &mut egui::Ui, _f: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.themed {
            self.themed = true;
            theme::apply(&ctx, false);
        }
        let p = theme::pal(false);
        // kepala
        egui::Panel::top("head").frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin::symmetric(16, 12))).show(ui, |ui| {
            let un = self.uninstall.is_some();
            ui.label(RichText::new(if un { tr("Remove AllInMarkdown") } else if self.upgrade { tr("Update AllInMarkdown") } else { tr("Install AllInMarkdown") }).size(18.0).family(theme::fam(true, false)));
            ui.label(RichText::new(format!("{}  ·  Pandu Studio", trf("Version {0}", &[&install::VERSION]))).color(p.muted));
        });
        let mut go = false;
        let mut close = false;
        let mut next: Option<Page> = None;
        egui::Panel::bottom("foot").frame(egui::Frame::new().fill(p.chrome).inner_margin(egui::Margin::symmetric(16, 10))).show(ui, |ui| match &self.page {
            Page::Options => match ui::buttons(ui, &[if self.uninstall.is_some() { tr("Remove") } else { tr("Install") }, tr("Cancel")]) {
                Some(0) => go = true,
                Some(_) => close = true,
                None => {}
            },
            Page::Work(..) => {
                ui.add_space(34.0);
            }
            Page::Finish(r) => {
                let names: &[&str] = if r.is_err() { &[tr("Try again"), tr("Close")] } else { &[tr("Close")] };
                match ui::buttons(ui, names) {
                    Some(0) if r.is_err() => next = Some(Page::Options),
                    Some(_) => close = true,
                    None => {}
                }
            }
        });
        egui::CentralPanel::no_frame().frame(egui::Frame::new().fill(p.chrome).inner_margin(16)).show(ui, |ui| match &mut self.page {
            Page::Options if self.uninstall.is_some() => {
                ui.label(tr("The program, its shortcuts and its registration will be removed. Your documents are never touched."));
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(self.uninstall.as_ref().unwrap().display().to_string()).weak()).truncate());
                ui.add_space(10.0);
                ui.checkbox(&mut self.wipe, tr("Also delete settings and unsaved backups"));
            }
            Page::Options => {
                ui.horizontal(|ui| {
                    ui.label(tr("Language"));
                    for (c, n) in [("en", "English"), ("id", "Bahasa Indonesia")] {
                        if ui.radio(self.plan.lang == c, n).clicked() {
                            self.plan.lang = c.into();
                            set_lang(c);
                        }
                    }
                });
                ui::group(ui, p, tr("Install folder"), |ui| {
                    ui.horizontal(|ui| {
                        ui.add_enabled(!self.upgrade, egui::TextEdit::singleline(&mut self.dir).desired_width(360.0));
                        if ui.add_enabled(!self.upgrade, egui::Button::new(tr("Browse…"))).clicked() {
                            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                                self.dir = d.join("AllInMarkdown").display().to_string();
                            }
                        }
                    });
                    ui.weak(tr("Installs for this user only. No administrator rights are needed."));
                });
                ui::group(ui, p, tr("Options"), |ui| {
                    ui.checkbox(&mut self.plan.start_menu, tr("Start menu shortcut"));
                    ui.checkbox(&mut self.plan.desktop, tr("Desktop shortcut"));
                    ui.checkbox(&mut self.plan.assoc, tr("Offer AllInMarkdown for .md files (Open with, Default apps)"));
                });
                if !self.err.is_empty() {
                    ui.colored_label(p.caution, &self.err);
                }
            }
            Page::Work(f, t, _) => {
                ui.add_space(40.0);
                ui.label(t.as_str());
                ui.add(egui::ProgressBar::new(*f).corner_radius(0).desired_height(20.0).show_percentage());
            }
            Page::Finish(Ok(w)) => {
                ui.add_space(10.0);
                ui.label(RichText::new(if self.uninstall.is_some() { tr("AllInMarkdown was removed.") } else { tr("AllInMarkdown is installed.") }).size(15.0));
                ui.add_space(8.0);
                for x in w.iter() {
                    ui.colored_label(p.warning, format!("⚠ {x}"));
                }
                if self.uninstall.is_none() {
                    ui.checkbox(&mut self.launch, tr("Start AllInMarkdown now"));
                    ui.add_space(8.0);
                    ui.weak(tr("To open .md files by double-click, use Settings > Default app for .md… in the program."));
                }
            }
            Page::Finish(Err(e)) => {
                ui.add_space(10.0);
                ui.label(RichText::new(tr("Nothing was changed.")).size(15.0));
                ui.add_space(8.0);
                ui.colored_label(p.caution, e.as_str());
            }
        });
        if let Page::Work(f, t, rx) = &mut self.page {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Step(a, b) => (*f, *t) = (a, b),
                    Msg::End(r) => next = Some(Page::Finish(r)),
                }
            }
        }
        if let Some(n) = next {
            self.page = n;
        }
        if go {
            self.err.clear();
            if self.uninstall.is_none() {
                self.plan.dir = PathBuf::from(self.dir.trim());
                if let Err(e) = install::check_dir(&self.plan.dir) {
                    self.err = e;
                    return;
                }
            }
            self.start(&ctx);
        }
        if close {
            if self.launch && self.uninstall.is_none() && matches!(self.page, Page::Finish(Ok(_))) {
                let _ = std::process::Command::new(self.plan.dir.join(install::EXE)).spawn();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // jangan menutup di tengah pemasangan
        if ctx.input(|i| i.viewport().close_requested()) && matches!(self.page, Page::Work(..)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }

    }
}
