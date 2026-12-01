//! Pemuat gambar lokal di thread latar. Tidak pernah mengakses jaringan.
use aim_core::i18n::tr;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver, Sender},
    time::SystemTime,
};

pub enum Pic {
    Loading,
    Failed(String),
    Ready(TextureHandle, [usize; 2]),
}

struct Entry {
    pic: Pic,
    mtime: Option<SystemTime>,
    used: f64,
    checked: f64,
}

type Msg = (String, Result<(ColorImage, [usize; 2]), String>);

pub struct Images {
    map: HashMap<String, Entry>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

const MAX_SIDE: u32 = 2048;

fn decode(bytes: &[u8], svg: bool, max: u32) -> Result<(ColorImage, [usize; 2]), String> {
    if svg {
        let t = resvg::usvg::Tree::from_data(bytes, &Default::default()).map_err(|e| e.to_string())?;
        let s = t.size();
        let k = (max as f32 / s.width().max(s.height())).min(2.0);
        let (w, h) = ((s.width() * k).ceil().max(1.0) as u32, (s.height() * k).ceil().max(1.0) as u32);
        let mut px = resvg::tiny_skia::Pixmap::new(w, h).ok_or(tr("invalid SVG size"))?;
        resvg::render(&t, resvg::tiny_skia::Transform::from_scale(k, k), &mut px.as_mut());
        return Ok((ColorImage::from_rgba_premultiplied([w as usize, h as usize], px.data()), [s.width() as usize, s.height() as usize]));
    }
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(512 << 20);
    r.limits(lim);
    let im = r.decode().map_err(|e| e.to_string())?;
    let orig = [im.width() as usize, im.height() as usize];
    let im = if im.width().max(im.height()) > max { im.resize(max, max, image::imageops::FilterType::Triangle) } else { im };
    let c = im.to_rgba8();
    Ok((ColorImage::from_rgba_unmultiplied([c.width() as usize, c.height() as usize], &c), orig))
}

fn b64(s: &str) -> Vec<u8> {
    let mut o = Vec::new();
    let (mut a, mut n) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        a = a << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((a >> n) as u8);
        }
    }
    o
}

/// Isi data: URI -> byte
pub fn data_uri(u: &str) -> Option<Vec<u8>> {
    let (head, body) = u.strip_prefix("data:")?.split_once(',')?;
    Some(if head.contains("base64") { b64(body) } else { aim_core::assets::url_decode(body).into_bytes() })
}

impl Images {
    pub fn new() -> Images {
        let (tx, rx) = channel();
        Images { map: HashMap::new(), tx, rx }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((k, r)) = self.rx.try_recv() {
            if let Some(e) = self.map.get_mut(&k) {
                e.pic = match r {
                    Ok((c, o)) => Pic::Ready(ctx.load_texture(&k, c, TextureOptions::LINEAR), o),
                    Err(m) => Pic::Failed(m),
                };
            }
        }
        // hemat memori: buang gambar yang lama tak dipakai
        if self.map.len() > 48 {
            let now = ctx.input(|i| i.time);
            self.map.retain(|_, e| now - e.used < 20.0 || matches!(e.pic, Pic::Loading));
        }
    }

    pub fn clear(&mut self) {
        self.map.retain(|_, e| matches!(e.pic, Pic::Loading));
    }

    fn spawn(&self, ctx: &egui::Context, key: String, max: u32, read: impl FnOnce() -> Result<(Vec<u8>, bool), String> + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read().and_then(|(b, svg)| decode(&b, svg, max)))).unwrap_or_else(|_| Err(tr("damaged image").into()));
            let _ = tx.send((key, r));
            ctx.request_repaint();
        });
    }

    pub fn file(&mut self, ctx: &egui::Context, p: &Path, thumb: bool) -> &Pic {
        let key = format!("{}{}", if thumb { "t:" } else { "" }, p.display());
        let now = ctx.input(|i| i.time);
        let stat = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let mut load = false;
        match self.map.get_mut(&key) {
            Some(e) => {
                e.used = now;
                if now - e.checked > 1.5 && !matches!(e.pic, Pic::Loading) {
                    e.checked = now;
                    let m = stat(p);
                    if m != e.mtime {
                        e.mtime = m;
                        load = true;
                    }
                }
            }
            None => {
                load = true;
                self.map.insert(key.clone(), Entry { pic: Pic::Loading, mtime: stat(p), used: now, checked: now });
            }
        }
        if load {
            let path: PathBuf = p.into();
            self.spawn(ctx, key.clone(), if thumb { 160 } else { MAX_SIDE }, move || {
                let b = std::fs::read(&path).map_err(|_| tr("file not found").to_string())?;
                let svg = aim_core::assets::sniff(&b) == Some("svg");
                Ok((b, svg))
            });
        }
        &self.map[&key].pic
    }

    pub fn data(&mut self, ctx: &egui::Context, uri: &str) -> &Pic {
        let key = format!("d:{:x}", aim_core::assets::hash(uri.as_bytes()));
        let now = ctx.input(|i| i.time);
        if !self.map.contains_key(&key) {
            self.map.insert(key.clone(), Entry { pic: Pic::Loading, mtime: None, used: now, checked: now });
            let u = uri.to_string();
            self.spawn(ctx, key.clone(), MAX_SIDE, move || {
                let b = data_uri(&u).ok_or(tr("invalid data URI"))?;
                let svg = u.starts_with("data:image/svg");
                Ok((b, svg))
            });
        }
        let e = self.map.get_mut(&key).unwrap();
        e.used = now;
        &self.map[&key].pic
    }
}

/// ColorImage -> PNG
pub fn to_png(c: &ColorImage) -> Option<Vec<u8>> {
    let px: Vec<u8> = c.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
    let im = image::RgbaImage::from_raw(c.size[0] as u32, c.size[1] as u32, px)?;
    // papan klip tanpa alfa lebih kecil sebagai RGB
    let opaque = im.pixels().all(|p| p.0[3] == 255);
    let mut o = std::io::Cursor::new(Vec::new());
    let d = image::DynamicImage::ImageRgba8(im);
    let d = if opaque { image::DynamicImage::ImageRgb8(d.to_rgb8()) } else { d };
    d.write_to(&mut o, image::ImageFormat::Png).ok()?;
    Some(o.into_inner())
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64() {
        assert_eq!(super::b64("aGFsbw=="), b"halo");
        assert_eq!(super::data_uri("data:text/plain,a%20b").unwrap(), b"a b");
    }
}
