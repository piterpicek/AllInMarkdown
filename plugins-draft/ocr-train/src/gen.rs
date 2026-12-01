//! Pembangkit data sintetis: teks acak dirender dengan font Windows lalu dirusak
//! (blur, derau, resolusi rendah, miring) agar menyerupai hasil pindai.
use ab_glyph::{Font, FontVec, Glyph, GlyphId, PxScale, ScaleFont};
use aim_ocr::nn::{charset, LINE_H};

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn r(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn n(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn p(&mut self, p: f32) -> bool {
        self.f() < p
    }
}

const FONTS: &str = "arial arialbd ariali arialbi ARIALN ARIALNB times timesbd timesi timesbi calibri calibrib calibrii calibril cambria cambriab cambriai segoeui segoeuib segoeuii segoeuil seguisb verdana verdanab verdanai tahoma tahomabd georgia georgiab georgiai trebuc trebucbd trebucit cour courbd couri consola consolab Candara Candarab constan constanb constani corbel corbelb pala palab palai GARA GARABD GARAIT framd GOTHIC GOTHICB BOOKOS BOOKOSB CENTURY CENSCBK SCHLBKB BKANT comic l_10646 micross bahnschrift sylfaen GIL_____ GILB____ ROCK PER_____ TCM_____ FRABK LSANS CALIFR Aptos lucon ebrima gadugi Nirmala BELL MAIAN HTOWERT";

const WORDS: &str = "yang dan di dari untuk dengan pada adalah ini itu tidak akan dalam oleh sebagai atau juga telah dapat karena ada kami anda saya mereka kita tersebut lebih sudah harus bisa secara antara setelah sebelum seperti namun tetapi hingga sampai tentang melalui terhadap bagi serta agar jika maka bahwa hanya masih sangat semua setiap banyak beberapa tahun bulan hari minggu tanggal waktu jam laporan dokumen halaman gambar tabel lampiran surat nomor perihal kepada hormat terima kasih perusahaan pemerintah indonesia jakarta bandung surabaya kementerian pendidikan kesehatan ekonomi keuangan pembangunan masyarakat negara daerah provinsi kabupaten kecamatan desa jalan rumah sekolah universitas mahasiswa penelitian metode hasil pembahasan kesimpulan pendahuluan daftar pustaka latar belakang tujuan manfaat analisis data sistem aplikasi pengguna perangkat lunak program proyek kegiatan anggaran biaya harga jumlah total pajak faktur pembayaran rekening bank kontrak perjanjian pihak pertama kedua pasal ayat undang peraturan keputusan menteri direktur manajer kepala ketua sekretaris anggota tim rapat agenda notulen persetujuan pelaksanaan pengembangan peningkatan pengelolaan pelayanan kualitas produksi penjualan pemasaran pelanggan barang jasa gudang pengiriman alamat telepon email nama lahir agama pekerjaan status kewarganegaraan membaca menulis dipindai dikenali mengubah menyimpan memiliki melakukan menggunakan memberikan menghasilkan berdasarkan berikut sesuai bersama the of and to in is for that on with as are was by this from be or an at which have not it has were can will been their other more new one all also when there these into than time may such only most some between over after under used using report page figure table section chapter introduction method result discussion conclusion reference university department research study analysis model system design development process management information technology company customer service product market business financial account payment invoice amount date number name address phone order delivery quality project team meeting approval agreement contract party article government public policy law national international world people country city state year month week day first second third high low large small good better best important different possible available required following above below example value level rate change increase decrease control test software hardware network computer document scanned recognized file image text line word language";

pub struct Gen {
    pub fonts: Vec<FontVec>,
    words: Vec<&'static str>,
    set: Vec<char>,
}

impl Gen {
    pub fn new() -> Gen {
        let mut fonts = Vec::new();
        for f in FONTS.split_whitespace() {
            for ext in ["ttf", "ttc"] {
                if let Ok(b) = std::fs::read(format!("C:/Windows/Fonts/{f}.{ext}")) {
                    if let Ok(v) = FontVec::try_from_vec_and_index(b, 0) {
                        fonts.push(v);
                    }
                    break;
                }
            }
        }
        Gen { fonts, words: WORDS.split_whitespace().collect(), set: charset() }
    }
    fn word(&self, r: &mut Rng) -> String {
        let k = r.f();
        if k < 0.58 {
            let w = self.words[r.n(self.words.len())];
            let c = r.f();
            if c < 0.18 {
                let mut s = w.chars();
                s.next().unwrap().to_uppercase().collect::<String>() + s.as_str()
            } else if c < 0.28 {
                w.to_uppercase()
            } else {
                w.into()
            }
        } else if k < 0.70 {
            // kata semu agar model tidak menghafal kosakata
            let n = 2 + r.n(9);
            let up = r.f();
            (0..n)
                .map(|i| {
                    let c = (b'a' + r.n(26) as u8) as char;
                    if up < 0.2 || (up < 0.45 && i == 0) || (up > 0.92 && r.p(0.5)) { c.to_ascii_uppercase() } else { c }
                })
                .collect()
        } else if k < 0.84 {
            match r.n(9) {
                0 => format!("{}", r.n(10)),
                1 => format!("{}", r.n(100000)),
                2 => format!("{}.{:03},{:02}", r.n(999), r.n(1000), r.n(100)),
                3 => format!("{:02}/{:02}/{}", 1 + r.n(31), 1 + r.n(12), 1950 + r.n(100)),
                4 => format!("Rp{}.{:03}.{:03}", r.n(999), r.n(1000), r.n(1000)),
                5 => format!("{}%", r.n(101)),
                6 => format!("{}.{}", r.n(50), r.n(50)),
                7 => format!("({})", r.n(1000)),
                _ => format!("{:02}:{:02}", r.n(24), r.n(60)),
            }
        } else if k < 0.93 {
            (0..1 + r.n(6)).map(|_| self.set[1 + r.n(94)]).collect()
        } else {
            (0..1 + r.n(4)).map(|_| self.set[1 + r.n(self.set.len() - 1)]).collect()
        }
    }
    pub fn text(&self, r: &mut Rng) -> String {
        let n = 1 + r.n(6);
        let mut s = String::new();
        for i in 0..n {
            if i > 0 {
                s.push(' ');
            }
            s += &self.word(r);
            let e = r.f();
            if e < 0.17 {
                s.push([',', ',', '.', '.', ':', ';', '?', '.'][r.n(8)]);
            }
            if s.chars().count() > 34 {
                break;
            }
        }
        s
    }

    /// Render tinta=1 di atas 0; None bila font tak punya salah satu glif.
    fn render(&self, r: &mut Rng, text: &str, font: &FontVec, size: f32) -> Option<(Vec<f32>, usize, usize)> {
        let sf = font.as_scaled(PxScale { x: size * r.r(0.92, 1.08), y: size });
        let track = if r.p(0.3) { r.r(-0.02, 0.10) * size } else { 0.0 };
        let mut x = 4.0;
        let base = sf.ascent() + 4.0;
        let mut glyphs: Vec<Glyph> = Vec::new();
        let mut last: Option<GlyphId> = None;
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            if id.0 == 0 {
                return None;
            }
            if let Some(l) = last {
                x += sf.kern(l, id);
            }
            glyphs.push(Glyph { id, scale: sf.scale, position: ab_glyph::point(x, base) });
            x += sf.h_advance(id) + track;
            if ch == ' ' {
                x += r.r(-0.03, 0.18) * size;
            }
            last = Some(id);
        }
        let (w, h) = ((x + 6.0).ceil() as usize, (sf.ascent() - sf.descent() + 8.0).ceil() as usize);
        let mut img = vec![0.0f32; w * h];
        for g in glyphs {
            if let Some(o) = font.outline_glyph(g) {
                let b = o.px_bounds();
                o.draw(|gx, gy, c| {
                    let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                        let p = &mut img[py as usize * w + px as usize];
                        *p = p.max(c);
                    }
                });
            }
        }
        Some((img, w, h))
    }

    /// (tensor 1x32xW ternormalisasi, W, label)
    pub fn sample(&self, r: &mut Rng) -> (Vec<f32>, usize, String) {
        loop {
            let text = self.text(r);
            let font = &self.fonts[r.n(self.fonts.len())];
            // ukuran render mensimulasikan 100..400 dpi
            let size = if r.p(0.25) { r.r(13.0, 20.0) } else { r.r(18.0, 52.0) };
            let Some((mut img, w, mut h)) = self.render(r, &text, font, size) else { continue };
            if r.p(0.5) {
                let sl = r.r(-0.012, 0.012);
                let sh = r.r(-0.08, 0.08);
                let extra = ((w as f32 * sl).abs().ceil() as usize) + 2;
                let nh = h + 2 * extra;
                let mut o = vec![0.0; w * nh];
                for y in 0..nh {
                    for x in 0..w {
                        let fy = y as f32 - extra as f32 - (x as f32 - w as f32 / 2.0) * sl;
                        let fx = x as f32 + (fy - h as f32 / 2.0) * sh;
                        o[y * w + x] = bil(&img, w, h, fx, fy);
                    }
                }
                img = o;
                h = nh;
            }
            if r.p(0.45) {
                blur(&mut img, w, h, r.r(0.2, 0.9) * size / 32.0);
            }
            if r.p(0.35) {
                // tinta menebal / menipis
                let th = r.r(0.25, 0.75);
                let k = r.r(3.0, 12.0);
                for v in &mut img {
                    *v = 1.0 / (1.0 + (-(*v - th) * k).exp());
                }
                let m = img.iter().cloned().fold(0.0, f32::max).max(0.1);
                img.iter_mut().for_each(|v| *v /= m);
            }
            // potong ketat seperti yang dilakukan analisis layout
            let ink = |y: usize| img[y * w..(y + 1) * w].iter().any(|v| *v > 0.45);
            let Some(y0) = (0..h).find(|&y| ink(y)) else { continue };
            let y1 = (0..h).rev().find(|&y| ink(y)).unwrap() + 1;
            let col = |x: usize| (0..h).any(|y| img[y * w + x] > 0.45);
            let x0 = (0..w).find(|&x| col(x)).unwrap();
            let x1 = (0..w).rev().find(|&x| col(x)).unwrap() + 1;
            let (mut t, mut b) = (y0 as f32, y1 as f32);
            // teks pendek tanpa penanda tinggi: sertakan kotak setinggi huruf
            let min_h = size * r.r(0.5, 0.75);
            if b - t < min_h {
                let full_t = 4.0 + size * 0.05;
                let full_b = full_t + size * 0.95;
                t = t.min(full_t.max(b - size));
                b = b.max(full_b.min(t + size));
            }
            let ih = b - t;
            t -= ih * r.r(-0.03, 0.08);
            b += ih * r.r(-0.03, 0.08);
            let tx0 = x0 as f32 - ih * r.r(0.0, 0.25);
            let tx1 = x1 as f32 + ih * r.r(0.0, 0.25);
            let inner = LINE_H - 4;
            let sc = inner as f32 / (b - t);
            let sx = sc * r.r(0.92, 1.1);
            let nw = (((tx1 - tx0) * sx).ceil() as usize).div_ceil(4) * 4;
            if !(16..=900).contains(&nw) {
                continue;
            }
            let o = aim_ocr::resample(&img, w, h, tx0, t, 1.0 / sx, 1.0 / sc, nw, inner, 0.0);
            let mut full = vec![0.0; LINE_H * nw];
            full[2 * nw..(2 + inner) * nw].copy_from_slice(&o);
            // kontras, latar, derau
            let bg = r.r(0.0, 0.25);
            let fg = r.r(0.65, 1.0);
            let ns = if r.p(0.6) { r.r(0.0, 0.10) } else { 0.0 };
            let grad = r.r(-0.1, 0.1);
            let salt = if r.p(0.15) { 0.006 } else { 0.0 };
            for (i, v) in full.iter_mut().enumerate() {
                let g = grad * (i % nw) as f32 / nw as f32;
                *v = bg + g + (fg - bg) * *v + ns * (r.f() + r.f() - 1.0);
                if salt > 0.0 && r.p(salt) {
                    *v = r.f();
                }
            }
            if r.p(0.06) {
                let y = LINE_H - 2 - r.n(2);
                full[y * nw..(y + 1) * nw].fill(fg);
            }
            aim_ocr::normalize(&mut full);
            return (full, nw, text);
        }
    }
}

fn bil(im: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |xx: f32, yy: f32| if xx < 0.0 || yy < 0.0 || xx >= w as f32 || yy >= h as f32 { 0.0 } else { im[yy as usize * w + xx as usize] };
    (at(x0, y0) * (1.0 - fx) + at(x0 + 1.0, y0) * fx) * (1.0 - fy) + (at(x0, y0 + 1.0) * (1.0 - fx) + at(x0 + 1.0, y0 + 1.0) * fx) * fy
}

fn blur(im: &mut [f32], w: usize, h: usize, s: f32) {
    if s < 0.15 {
        return;
    }
    let k: Vec<f32> = (-3i32..=3).map(|i| (-(i * i) as f32 / (2.0 * s * s)).exp()).collect();
    let z: f32 = k.iter().sum();
    let mut t = vec![0.0; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut a = 0.0;
            for (j, kv) in k.iter().enumerate() {
                let xx = x as i32 + j as i32 - 3;
                if xx >= 0 && (xx as usize) < w {
                    a += kv * im[y * w + xx as usize];
                }
            }
            t[y * w + x] = a / z;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut a = 0.0;
            for (j, kv) in k.iter().enumerate() {
                let yy = y as i32 + j as i32 - 3;
                if yy >= 0 && (yy as usize) < h {
                    a += kv * t[yy as usize * w + x];
                }
            }
            im[y * w + x] = a / z;
        }
    }
}
