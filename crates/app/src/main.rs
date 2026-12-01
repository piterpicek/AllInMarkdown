#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assoc;
mod buffer;
mod dialogs;
mod doc;
#[cfg(any(debug_assertions, feature = "drive"))]
mod drive;
mod editor;
mod hl;
mod images;
mod instance;
mod md;
mod ops;
mod panels;
mod preview;
mod store;
mod theme;
mod ui;

use eframe::egui;

/// Ikon kecil digambar langsung: lembar dengan "M↓".
fn icon() -> egui::IconData {
    const N: usize = 64;
    let mut px = vec![0u8; N * N * 4];
    let mut put = |x: usize, y: usize, c: [u8; 3]| {
        if x < N && y < N {
            px[(y * N + x) * 4..][..4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    };
    for y in 8..56 {
        for x in 2..62 {
            put(x, y, [9, 105, 218]);
        }
    }
    for y in 20..45 {
        for t in 0..5 {
            put(10 + t, y, [255; 3]);
            put(31 + t, y, [255; 3]);
            put(48 + t, y.min(36), [255; 3]);
        }
        let d = (y - 20) / 2;
        if d < 9 {
            for t in 0..5 {
                put(12 + d + t, y, [255; 3]);
                put(29 - d + t, y, [255; 3]);
            }
        }
    }
    for k in 0..9 {
        for x in (42 + k)..(59 - k) {
            put(x, 36 + k, [255; 3]);
        }
    }
    egui::IconData { rgba: px, width: N as u32, height: N as u32 }
}

fn main() -> eframe::Result {
    let args: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let inst = match instance::start(&store::dir(), &args) {
        instance::Start::Forwarded => return Ok(()),
        instance::Start::First(i) => i,
    };
    let store = store::load();
    let size = store.win.unwrap_or([1180.0, 760.0]);
    let opt = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("AllInMarkdown").with_inner_size(size).with_min_inner_size([560.0, 360.0]).with_icon(icon()).with_drag_and_drop(true),
        persist_window: false,
        multisampling: 0,
        depth_buffer: 0,
        ..Default::default()
    };
    eframe::run_native("AllInMarkdown", opt, Box::new(move |cc| Ok(Box::new(app::App::new(cc, store, args, inst)))))
}
