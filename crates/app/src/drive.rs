//! Penggerak uji (hanya build debug): jalankan skrip dari berkas di env AIM_DRIVE.
//! Baris: wait N | click X Y [N] | move X Y | drag X Y X2 Y2 | scroll X Y DY | text ... | paste ... | key Ctrl+Shift+F | shot BERKAS | drop BERKAS | quit
use eframe::egui::{self, vec2, Event, Key, Modifiers, PointerButton, Pos2, RawInput};
use std::collections::VecDeque;

#[derive(Default)]
pub struct Drive {
    steps: VecDeque<String>,
    queue: VecDeque<Vec<Event>>,
    wait: u32,
    pub cpu: Vec<f32>,
    shot: Option<String>,
    log: Option<std::path::PathBuf>,
}

fn mods(s: &str) -> (Modifiers, &str) {
    let mut m = Modifiers::default();
    let mut r = s;
    while let Some((a, b)) = r.split_once('+') {
        match a {
            "Ctrl" => {
                m.ctrl = true;
                m.command = true;
            }
            "Shift" => m.shift = true,
            "Alt" => m.alt = true,
            _ => break,
        }
        r = b;
    }
    (m, r)
}

impl Drive {
    pub fn from_env() -> Option<Drive> {
        let p = std::env::var("AIM_DRIVE").ok()?;
        let s = std::fs::read_to_string(&p).ok()?;
        Some(Drive { steps: s.lines().map(String::from).filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect(), log: Some(p.into()), ..Default::default() })
    }
    pub fn hook(&mut self, ctx: &egui::Context, raw: &mut RawInput) {
        ctx.request_repaint();
        if self.shot.as_ref().map(|f| std::path::Path::new(f).exists()).unwrap_or(false) {
            self.shot = None;
        }
        // abaikan tetikus asli selama uji
        raw.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerGone | Event::PointerButton { .. } | Event::MouseMoved(_)));
        raw.focused = true;
        if let Some(v) = self.queue.pop_front() {
            raw.events.extend(v);
            return;
        }
        if self.shot.is_some() {
            return;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        let Some(l) = self.steps.pop_front() else { return };
        let (cmd, rest) = l.split_once(' ').unwrap_or((l.as_str(), ""));
        let f: Vec<f32> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        let btn = |p: Pos2, down: bool, b: PointerButton| Event::PointerButton { pos: p, button: b, pressed: down, modifiers: Modifiers::default() };
        let mv = |p: Pos2| vec![Event::PointerMoved(p)];
        match cmd {
            "wait" => self.wait = f[0] as u32,
            "move" => self.queue.push_back(mv(Pos2::new(f[0], f[1]))),
            "click" | "rclick" => {
                let p = Pos2::new(f[0], f[1]);
                let b = if cmd == "click" { PointerButton::Primary } else { PointerButton::Secondary };
                self.queue.push_back(mv(p));
                self.queue.push_back(vec![]);
                for _ in 0..f.get(2).copied().unwrap_or(1.0) as u32 {
                    self.queue.push_back(vec![btn(p, true, b)]);
                    self.queue.push_back(vec![btn(p, false, b)]);
                }
                self.queue.push_back(vec![]);
            }
            "drag" => {
                let (a, z) = (Pos2::new(f[0], f[1]), Pos2::new(f[2], f[3]));
                self.queue.push_back(mv(a));
                self.queue.push_back(vec![]);
                self.queue.push_back(vec![btn(a, true, PointerButton::Primary)]);
                for k in 1..=6 {
                    self.queue.push_back(mv(a + (z - a) * (k as f32 / 6.0)));
                }
                self.queue.push_back(vec![btn(z, false, PointerButton::Primary)]);
                self.queue.push_back(vec![]);
            }
            "scroll" => {
                self.queue.push_back(mv(Pos2::new(f[0], f[1])));
                self.queue.push_back(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, source: egui::MouseWheelSource::Wheel, delta: vec2(0.0, f[2]), phase: egui::TouchPhase::Move, modifiers: Modifiers::default() }]);
                self.wait = 30;
            }
            "text" => {
                for c in rest.chars() {
                    self.queue.push_back(vec![Event::Text(c.to_string())]);
                }
            }
            "paste" => self.queue.push_back(vec![Event::Paste(rest.replace("\\n", "\n"))]),
            "image" => self.queue.push_back(vec![Event::PasteImage(std::sync::Arc::new(egui::ColorImage::filled([40, 30], egui::Color32::from_rgb(200, 60, 60))))]),
            "key" => {
                let (m, k) = mods(rest.trim());
                if let Some(key) = Key::from_name(k) {
                    for pressed in [true, false] {
                        self.queue.push_back(vec![Event::ModifiersChanged(m), Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m }]);
                    }
                    self.queue.push_back(vec![Event::ModifiersChanged(Modifiers::default())]);
                }
            }
            "perf" => {
                use std::io::Write;
                let n = self.cpu.len().max(1);
                let (avg, max) = (self.cpu.iter().sum::<f32>() / n as f32, self.cpu.iter().cloned().fold(0.0, f32::max));
                if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(self.log.clone().unwrap().with_extension("perf")) {
                    let _ = writeln!(f, "{rest}: {n} bingkai, rata {:.2} ms, maks {:.2} ms", avg * 1000.0, max * 1000.0);
                }
                self.cpu.clear();
            }
            "copy" => self.queue.push_back(vec![Event::Copy]),
            "shot" => {
                let f = rest.trim().to_string();
                let _ = std::fs::remove_file(&f);
                self.shot = Some(f.clone());
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |im| {
                    if let Some(b) = crate::images::to_png(&im) {
                        let _ = std::fs::write(f, b);
                    }
                })));
            }
            "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            _ => {
                if let Some(p) = &self.log {
                    let _ = std::fs::write(p.with_extension("err"), format!("perintah tak dikenal: {l}"));
                }
            }
        }
    }
}
