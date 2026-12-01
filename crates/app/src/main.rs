#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod buffer;
mod dialogs;
mod doc;
#[cfg(any(debug_assertions, feature = "drive"))]
mod drive;
mod editor;
mod fallback;
mod fonts;
mod hl;
mod images;
mod instance;
#[cfg(target_os = "macos")]
mod macos;
mod lang;
mod md;
mod ops;
mod panels;
mod preview;
mod rich;
mod store;
mod theme;
mod titlebar;
mod ui;

use eframe::egui;

fn icon() -> egui::IconData {
    image::load_from_memory(include_bytes!("../icon64.png"))
        .map(|i| {
            let i = i.to_rgba8();
            egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
        })
        .unwrap_or_default()
}

fn main() -> eframe::Result {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("AllInMarkdown {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let args: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let inst = match instance::start(&store::dir(), &args) {
        instance::Start::Forwarded => return Ok(()),
        instance::Start::First(i) => i,
    };
    #[cfg(target_os = "macos")]
    let finder = Some(macos::listen());
    #[cfg(not(target_os = "macos"))]
    let finder = None;
    let store = store::load();
    let size = store.win.unwrap_or([1180.0, 760.0]);
    let opt = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("AllInMarkdown").with_app_id("allinmarkdown").with_inner_size(size).with_min_inner_size([560.0, 360.0]).with_icon(icon()).with_drag_and_drop(true),
        persist_window: false,
        multisampling: 0,
        depth_buffer: 0,
        ..Default::default()
    };
    eframe::run_native(
        "AllInMarkdown",
        opt,
        Box::new(move |cc| {
            #[cfg(target_os = "macos")]
            macos::set_ctx(&cc.egui_ctx);
            Ok(Box::new(app::App::new(cc, store, args, inst, finder)))
        }),
    )
}
