//! Ambil gambar dari sumber PDF. JPEG disalin apa adanya (tanpa kompresi ulang);
//! format khusus PDF (Flate, CCITT, JBIG2, JPEG 2000) dijadikan PNG tanpa rugi.
use super::{dict, int, num, res, stream};
use image::{DynamicImage, GrayImage, ImageFormat, Luma, RgbImage, RgbaImage};
use lopdf::{Dictionary, Document, Object, Stream};
use std::io::Cursor;

const LIMIT: usize = 512 << 20;

enum Cs {
    Gray,
    Rgb,
    Cmyk,
    Lab,
    /// palet RGB
    Indexed(Vec<[u8; 3]>),
    /// Separation/DeviceN: jumlah komponen, fungsi warna sampel bila ada
    Tint(usize),
}
impl Cs {
    fn n(&self) -> usize {
        match self {
            Cs::Gray | Cs::Indexed(_) => 1,
            Cs::Rgb | Cs::Lab => 3,
            Cs::Cmyk => 4,
            Cs::Tint(n) => *n,
        }
    }
    fn rgb(&self, v: &[f32]) -> [u8; 3] {
        let q = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
        match self {
            Cs::Gray => [q(v[0]); 3],
            Cs::Rgb => [q(v[0]), q(v[1]), q(v[2])],
            Cs::Cmyk => cmyk(v[0], v[1], v[2], v[3]),
            Cs::Indexed(_) => [0; 3],
            Cs::Lab => {
                let (l, a, b) = (v[0] * 100.0, v[1] * 255.0 - 128.0, v[2] * 255.0 - 128.0);
                let fy = (l + 16.0) / 116.0;
                let f = |t: f32| if t > 6.0 / 29.0 { t * t * t } else { 3.0 * (6.0f32 / 29.0).powi(2) * (t - 4.0 / 29.0) };
                let (x, y, z) = (0.9505 * f(fy + a / 500.0), f(fy), 1.089 * f(fy - b / 200.0));
                let g = |c: f32| if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.max(0.0).powf(1.0 / 2.4) - 0.055 };
                [
                    q(g(3.2406 * x - 1.5372 * y - 0.4986 * z)),
                    q(g(-0.9689 * x + 1.8758 * y + 0.0415 * z)),
                    q(g(0.0557 * x - 0.2040 * y + 1.0570 * z)),
                ]
            }
            Cs::Tint(n) => {
                let t = v.iter().take(*n).cloned().fold(0.0, f32::max);
                [q(1.0 - t); 3]
            }
        }
    }
}

fn cmyk(c: f32, m: f32, y: f32, k: f32) -> [u8; 3] {
    let f = |x: f32| ((1.0 - x.clamp(0.0, 1.0)) * (1.0 - k.clamp(0.0, 1.0)) * 255.0).round() as u8;
    [f(c), f(m), f(y)]
}

fn colorspace(doc: &Document, o: &Object, rs: Option<&Dictionary>, depth: usize) -> Cs {
    if depth > 6 {
        return Cs::Gray;
    }
    let o = res(doc, o);
    if let Ok(n) = o.as_name() {
        return match n {
            b"DeviceGray" | b"G" | b"CalGray" => Cs::Gray,
            b"DeviceRGB" | b"RGB" | b"CalRGB" => Cs::Rgb,
            b"DeviceCMYK" | b"CMYK" => Cs::Cmyk,
            n => match rs.and_then(|r| dict(doc, r, b"ColorSpace")).and_then(|d| d.get(n).ok()) {
                Some(x) => colorspace(doc, x, None, depth + 1),
                None => Cs::Gray,
            },
        };
    }
    let Ok(a) = o.as_array() else { return Cs::Gray };
    let kind = a.first().and_then(|x| res(doc, x).as_name().ok()).unwrap_or(b"");
    match kind {
        b"ICCBased" => {
            let s = a.get(1).and_then(|x| stream(doc, x));
            match s.and_then(|s| int(doc, &s.dict, b"N")).unwrap_or(3) {
                1 => Cs::Gray,
                4 => Cs::Cmyk,
                _ => Cs::Rgb,
            }
        }
        b"Indexed" | b"I" if a.len() >= 4 => {
            let base = colorspace(doc, &a[1], rs, depth + 1);
            let table: Vec<u8> = match res(doc, &a[3]) {
                Object::String(b, _) => b.clone(),
                Object::Stream(s) => s.get_plain_content_with_limit(1 << 20).unwrap_or_default(),
                _ => vec![],
            };
            let n = base.n();
            Cs::Indexed(table.chunks_exact(n).map(|c| base.rgb(&c.iter().map(|b| *b as f32 / 255.0).collect::<Vec<_>>())).collect())
        }
        b"Separation" => Cs::Tint(1),
        b"DeviceN" => Cs::Tint(a.get(1).and_then(|x| res(doc, x).as_array().ok()).map(|v| v.len()).unwrap_or(1)),
        b"CalRGB" => Cs::Rgb,
        b"Lab" => Cs::Lab,
        b"Pattern" => Cs::Gray,
        _ if a.len() == 1 => colorspace(doc, &a[0], rs, depth + 1),
        _ => Cs::Gray,
    }
}

fn key<'a>(d: &'a Dictionary, long: &[u8], short: &[u8]) -> Option<&'a Object> {
    d.get(long).or_else(|_| d.get(short)).ok()
}

fn filter_list(doc: &Document, d: &Dictionary) -> Vec<Vec<u8>> {
    let Some(f) = key(d, b"Filter", b"F") else { return vec![] };
    let long = |n: &[u8]| -> Vec<u8> {
        match n {
            b"Fl" => b"FlateDecode".to_vec(),
            b"DCT" => b"DCTDecode".to_vec(),
            b"CCF" => b"CCITTFaxDecode".to_vec(),
            b"LZW" => b"LZWDecode".to_vec(),
            b"AHx" => b"ASCIIHexDecode".to_vec(),
            b"A85" => b"ASCII85Decode".to_vec(),
            b"RL" => b"RunLengthDecode".to_vec(),
            n => n.to_vec(),
        }
    };
    match res(doc, f) {
        Object::Name(n) => vec![long(n)],
        Object::Array(a) => a.iter().filter_map(|x| res(doc, x).as_name().ok().map(long)).collect(),
        _ => vec![],
    }
}

fn parms(doc: &Document, d: &Dictionary) -> Vec<Option<Dictionary>> {
    match key(d, b"DecodeParms", b"DP").map(|o| res(doc, o)) {
        Some(Object::Dictionary(p)) => vec![Some(p.clone())],
        Some(Object::Array(a)) => a.iter().map(|x| res(doc, x).as_dict().ok().cloned()).collect(),
        _ => vec![],
    }
}

/// Terapkan filter umum, sisakan filter gambar terakhir (bila ada).
fn unwrap_filters(doc: &Document, s: &Stream) -> Option<(Vec<u8>, Option<Vec<u8>>, Option<Dictionary>)> {
    let mut fs = filter_list(doc, &s.dict);
    let mut ps = parms(doc, &s.dict);
    ps.resize(fs.len(), None);
    let special = match fs.last().map(|v| v.as_slice()) {
        Some(b"DCTDecode" | b"JPXDecode" | b"CCITTFaxDecode" | b"JBIG2Decode") => fs.pop(),
        _ => None,
    };
    let sp = if special.is_some() { ps.pop().flatten() } else { None };
    if fs.is_empty() {
        return Some((s.content.clone(), special, sp));
    }
    let mut d = Dictionary::new();
    d.set("Filter", Object::Array(fs.into_iter().map(Object::Name).collect()));
    let resolved: Vec<Object> = ps
        .into_iter()
        .map(|p| match p {
            Some(p) => {
                let mut q = Dictionary::new();
                for (k, v) in p.iter() {
                    q.set(k.clone(), res(doc, v).clone());
                }
                Object::Dictionary(q)
            }
            None => Object::Null,
        })
        .collect();
    if resolved.iter().any(|o| !o.is_null()) {
        // satu filter: kamus tunggal lebih aman daripada larik
        let one = resolved.len() == 1;
        d.set("DecodeParms", if one { resolved.into_iter().next().unwrap() } else { Object::Array(resolved) });
    }
    let t = Stream::new(d, s.content.clone());
    Some((t.get_plain_content_with_limit(LIMIT).ok()?, special, sp))
}

struct Bits {
    w: usize,
    row: Vec<bool>,
    out: Vec<bool>,
}
impl Bits {
    fn flush(&mut self) {
        self.row.resize(self.w, false);
        self.out.append(&mut self.row);
    }
}
impl hayro_ccitt::Decoder for Bits {
    fn push_row(&mut self, ch: &[u32]) {
        let base = self.out.len();
        self.out.resize(base + self.w, false);
        for c in ch.chunks(2) {
            let a = (c[0] as usize).min(self.w);
            let b = c.get(1).map(|v| *v as usize).unwrap_or(self.w).min(self.w);
            self.out[base + a..base + b.max(a)].fill(true);
        }
    }
}
impl hayro_jbig2::Decoder for Bits {
    fn push_pixel(&mut self, black: bool) {
        if self.row.len() < self.w {
            self.row.push(black);
        }
    }
    fn push_pixel_chunk(&mut self, black: bool, n: u32) {
        let k = (self.row.len() + n as usize * 8).min(self.w);
        self.row.resize(k, black);
    }
    fn next_line(&mut self) {
        self.flush();
    }
}

/// Keluaran: (byte, ekstensi).
pub fn extract(doc: &Document, s: &Stream, rs: Option<&Dictionary>) -> Option<(Vec<u8>, &'static str)> {
    let d = &s.dict;
    let geti = |l: &[u8], sh: &[u8]| key(d, l, sh).and_then(|o| num(res(doc, o))).map(|v| v as i64);
    let w = geti(b"Width", b"W")?.max(0) as usize;
    let h = geti(b"Height", b"H")?.max(0) as usize;
    if w == 0 || h == 0 || w.checked_mul(h)? > 400_000_000 {
        return None;
    }
    let mask = key(d, b"ImageMask", b"IM").map(|o| matches!(res(doc, o), Object::Boolean(true))).unwrap_or(false);
    let (data, special, sp) = unwrap_filters(doc, s)?;
    let decode: Option<Vec<f32>> = key(d, b"Decode", b"D").and_then(|o| res(doc, o).as_array().ok()).map(|a| a.iter().filter_map(|x| num(res(doc, x))).map(|v| v as f32).collect());
    let smask = d.get(b"SMask").ok().and_then(|o| stream(doc, o)).and_then(|m| alpha(doc, m, false));
    let hard = match d.get(b"Mask").ok().map(|o| res(doc, o)) {
        Some(Object::Stream(m)) => alpha(doc, m, true),
        _ => None,
    };
    let smask = smask.or(hard);
    let cs = || key(d, b"ColorSpace", b"CS").map(|o| colorspace(doc, o, rs, 0));

    let img: DynamicImage = match special.as_deref() {
        Some(b"DCTDecode") => {
            let comps = jpeg_components(&data);
            if smask.is_none() && comps != Some(4) && decode.is_none() && !matches!(cs(), Some(Cs::Indexed(_) | Cs::Tint(_) | Cs::Lab)) && data.starts_with(&[0xFF, 0xD8]) {
                return Some((data, "jpg"));
            }
            let invert = matches!(&decode, Some(v) if v.first() == Some(&1.0) && v.get(1) == Some(&0.0));
            let mut im = image::load_from_memory_with_format(&data, ImageFormat::Jpeg).ok()?;
            if invert && comps != Some(4) {
                im.invert();
            }
            im
        }
        Some(b"JPXDecode") => jpx(&data)?,
        Some(b"CCITTFaxDecode") => {
            let p = sp.unwrap_or_default();
            let k = int(doc, &p, b"K").unwrap_or(0);
            let b = |n: &[u8], def: bool| p.get(n).ok().and_then(|o| res(doc, o).as_bool().ok()).unwrap_or(def);
            let cols = int(doc, &p, b"Columns").unwrap_or(1728).clamp(1, 100_000) as u32;
            let st = hayro_ccitt::DecodeSettings {
                columns: cols,
                rows: int(doc, &p, b"Rows").filter(|r| *r > 0).unwrap_or(h as i64) as u32,
                end_of_block: b(b"EndOfBlock", true),
                end_of_line: b(b"EndOfLine", false),
                rows_are_byte_aligned: b(b"EncodedByteAlign", false),
                encoding: if k < 0 {
                    hayro_ccitt::EncodingMode::Group4
                } else if k == 0 {
                    hayro_ccitt::EncodingMode::Group3_1D
                } else {
                    hayro_ccitt::EncodingMode::Group3_2D
                },
                strict: false,
            };
            let mut bits = Bits { w: cols as usize, row: vec![], out: vec![] };
            let mut ctx = hayro_ccitt::DecoderContext::new(st);
            let _ = hayro_ccitt::decode(&data, &mut bits, &mut ctx);
            if bits.out.is_empty() {
                return None;
            }
            let black_is1 = b(b"BlackIs1", false);
            bilevel(&bits, w, h, black_is1, mask, decode.as_deref())
        }
        Some(b"JBIG2Decode") => {
            let g = sp.as_ref().and_then(|p| p.get(b"JBIG2Globals").ok()).and_then(|o| stream(doc, o)).and_then(|s| s.get_plain_content_with_limit(LIMIT).ok());
            let st = hayro_jbig2::DecodeSettings::default();
            let globals = g.as_ref().and_then(|g| hayro_jbig2::Globals::new(g, &st).ok());
            let page = hayro_jbig2::Page::new_embedded(&data, globals.as_ref(), &st).ok()?;
            let mut bits = Bits { w: page.width() as usize, row: vec![], out: vec![] };
            page.decode(&mut bits).ok()?;
            if !bits.row.is_empty() {
                bits.flush();
            }
            // JBIG2: 1 = hitam, PDF membalik menjadi 0 = hitam
            bilevel(&bits, w, h, false, mask, decode.as_deref())
        }
        _ => raw(doc, &data, w, h, mask, cs().unwrap_or(Cs::Gray), geti(b"BitsPerComponent", b"BPC").unwrap_or(8) as usize, decode.as_deref())?,
    };
    let img = match smask {
        Some(a) => with_alpha(img, a),
        None => img,
    };
    let mut o = Cursor::new(Vec::new());
    img.write_to(&mut o, ImageFormat::Png).ok()?;
    Some((o.into_inner(), "png"))
}

fn bilevel(b: &Bits, w: usize, h: usize, black_is1: bool, mask: bool, decode: Option<&[f32]>) -> DynamicImage {
    // nilai sampel: hitam -> (black_is1 ? 1 : 0); Decode [1 0] membalik
    let inv = decode.map(|d| d.first() == Some(&1.0)).unwrap_or(false);
    let mut g = GrayImage::from_pixel(w as u32, h as u32, Luma([255]));
    for (y, row) in b.out.chunks(b.w).take(h).enumerate() {
        for (x, black) in row.iter().take(w).enumerate() {
            let sample = *black == black_is1;
            let v = sample != inv;
            // masker stensil: nilai 0 = dicat (hitam)
            let _ = mask;
            g.put_pixel(x as u32, y as u32, Luma([if v { 255 } else { 0 }]));
        }
    }
    DynamicImage::ImageLuma8(g)
}

#[allow(clippy::too_many_arguments)]
fn raw(_doc: &Document, data: &[u8], w: usize, h: usize, mask: bool, cs: Cs, bpc: usize, decode: Option<&[f32]>) -> Option<DynamicImage> {
    let bpc = if mask { 1 } else { bpc };
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let cs = if mask { Cs::Gray } else { cs };
    let n = cs.n();
    let stride = (w * n * bpc).div_ceil(8);
    if data.len() < stride {
        return None;
    }
    let max = ((1u32 << bpc) - 1) as f32;
    let sample = |row: &[u8], i: usize| -> u32 {
        match bpc {
            8 => row[i] as u32,
            16 => u16::from_be_bytes([row[2 * i], row[2 * i + 1]]) as u32,
            b => (row[i * b / 8] as u32 >> (8 - b - (i * b) % 8)) & ((1 << b) - 1),
        }
    };
    let gray = matches!(cs, Cs::Gray);
    let mut rgb = if gray { vec![] } else { vec![255u8; w * h * 3] };
    let mut lum = if gray { vec![255u8; w * h] } else { vec![] };
    let mut v = vec![0f32; n];
    for y in 0..h {
        let Some(row) = data.get(y * stride..(y + 1) * stride) else { break };
        for x in 0..w {
            if let Cs::Indexed(p) = &cs {
                let mut ix = sample(row, x) as f32;
                if let Some([a, b, ..]) = decode {
                    ix = a + ix * (b - a) / max;
                }
                let c = p.get(ix as usize).copied().unwrap_or([0; 3]);
                rgb[(y * w + x) * 3..][..3].copy_from_slice(&c);
                continue;
            }
            for (k, o) in v.iter_mut().enumerate() {
                *o = sample(row, x * n + k) as f32 / max;
                if let Some(d) = decode {
                    if let (Some(a), Some(b)) = (d.get(2 * k), d.get(2 * k + 1)) {
                        if !matches!(cs, Cs::Lab) {
                            *o = a + *o * (b - a);
                        }
                    }
                }
            }
            if gray {
                lum[y * w + x] = (v[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            } else {
                rgb[(y * w + x) * 3..][..3].copy_from_slice(&cs.rgb(&v));
            }
        }
    }
    Some(if gray { DynamicImage::ImageLuma8(GrayImage::from_raw(w as u32, h as u32, lum)?) } else { DynamicImage::ImageRgb8(RgbImage::from_raw(w as u32, h as u32, rgb)?) })
}

fn jpx(data: &[u8]) -> Option<DynamicImage> {
    let img = hayro_jpeg2000::Image::new(data, &Default::default()).ok()?;
    let (w, h) = (img.width(), img.height());
    let mut ctx = Default::default();
    let dec = img.decode(&mut ctx).ok()?;
    let px = dec.data_u8();
    let n = img.color_space().num_channels() as usize + img.has_alpha() as usize;
    let a = img.has_alpha();
    let mut o = RgbaImage::new(w, h);
    for (p, c) in o.pixels_mut().zip(px.chunks_exact(n.max(1))) {
        let col = match n - a as usize {
            1 => [c[0]; 3],
            3 => [c[0], c[1], c[2]],
            4 => cmyk(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0),
            _ => [c[0]; 3],
        };
        p.0 = [col[0], col[1], col[2], if a { c[n - 1] } else { 255 }];
    }
    let i = DynamicImage::ImageRgba8(o);
    Some(if a { i } else { DynamicImage::ImageRgb8(i.to_rgb8()) })
}

/// Kanal alfa dari SMask (abu-abu) atau Mask (stensil, 1 = tersembunyi).
fn alpha(doc: &Document, s: &Stream, stencil: bool) -> Option<GrayImage> {
    let (b, _) = extract(doc, s, None)?;
    let mut g = image::load_from_memory(&b).ok()?.to_luma8();
    if stencil {
        image::imageops::invert(&mut g);
    }
    Some(g)
}

fn with_alpha(img: DynamicImage, a: GrayImage) -> DynamicImage {
    let mut c = img.to_rgba8();
    let a = if a.dimensions() == c.dimensions() { a } else { image::imageops::resize(&a, c.width(), c.height(), image::imageops::FilterType::Triangle) };
    if a.pixels().all(|p| p.0[0] == 255) {
        return img;
    }
    for (p, m) in c.pixels_mut().zip(a.pixels()) {
        p.0[3] = m.0[0];
    }
    DynamicImage::ImageRgba8(c)
}

fn jpeg_components(b: &[u8]) -> Option<u8> {
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let m = b[i + 1];
        if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
            return Some(b[i + 9]);
        }
        if m == 0xFF || m == 0 || (0xD0..=0xD9).contains(&m) {
            i += if m == 0xFF { 1 } else { 2 };
            continue;
        }
        i += 2 + u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
    }
    None
}
