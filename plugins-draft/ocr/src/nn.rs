//! Jaringan konvolusi kecil dengan forward dan backward buatan sendiri.
//! Masukan: citra baris 1 x 32 x W, keluaran: logits C x T (T = W/4).

use matrixmultiply::sgemm;

pub const LINE_H: usize = 32;

/// Himpunan karakter; kelas 0 adalah "blank" CTC, kelas i+1 = CHARSET[i].
pub const CHARSET: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~éèêëáàâäãåçñóòôöõúùûüíìîïßøæÉÈÁÀÄÅÇÑÓÖÜØ–—‘’“”•…€£©®°±×÷§½²³«»→";

pub fn charset() -> Vec<char> {
    CHARSET.chars().collect()
}
pub fn num_classes() -> usize {
    CHARSET.chars().count() + 1
}

#[derive(Clone, Debug)]
pub struct Conv {
    pub ci: usize,
    pub co: usize,
    pub kh: usize,
    pub kw: usize,
    pub s: usize,
    pub ph: usize,
    pub pw: usize,
    /// offset parameter: bobot lalu bias
    pub off: usize,
}

impl Conv {
    fn wlen(&self) -> usize {
        self.ci * self.kh * self.kw * self.co
    }
    pub fn nparams(&self) -> usize {
        self.wlen() + self.co
    }
    fn out(&self, h: usize, w: usize) -> (usize, usize) {
        ((h + 2 * self.ph - self.kh) / self.s + 1, (w + 2 * self.pw - self.kw) / self.s + 1)
    }
    /// Panggil f(baris kolom-matriks, indeks keluaran, indeks masukan) untuk tiap pasangan valid.
    #[inline]
    fn visit(&self, h: usize, w: usize, mut f: impl FnMut(usize, usize)) {
        let (oh, ow) = self.out(h, w);
        let n = oh * ow;
        let mut r = 0;
        for c in 0..self.ci {
            for ky in 0..self.kh {
                for kx in 0..self.kw {
                    let shift = kx as isize - self.pw as isize;
                    for oy in 0..oh {
                        let iy = (oy * self.s + ky) as isize - self.ph as isize;
                        if iy < 0 || iy >= h as isize {
                            continue;
                        }
                        let src = c * h * w + iy as usize * w;
                        let dst = r * n + oy * ow;
                        for ox in 0..ow {
                            let ix = (ox * self.s) as isize + shift;
                            if ix >= 0 && ix < w as isize {
                                f(dst + ox, src + ix as usize);
                            }
                        }
                    }
                    r += 1;
                }
            }
        }
    }
    fn forward(&self, p: &[f32], x: &[f32], h: usize, w: usize, col: &mut Vec<f32>) -> (Vec<f32>, usize, usize) {
        let (oh, ow) = self.out(h, w);
        let n = oh * ow;
        let k = self.ci * self.kh * self.kw;
        col.clear();
        col.resize(k * n, 0.0);
        self.visit(h, w, |d, s| col[d] = x[s]);
        let wt = &p[self.off..self.off + self.wlen()];
        let b = &p[self.off + self.wlen()..self.off + self.nparams()];
        let mut y = vec![0.0f32; self.co * n];
        let ni = n as isize;
        unsafe { sgemm(self.co, k, n, 1.0, wt.as_ptr(), k as isize, 1, col.as_ptr(), ni, 1, 0.0, y.as_mut_ptr(), ni, 1) };
        for c in 0..self.co {
            for v in &mut y[c * n..(c + 1) * n] {
                *v += b[c];
            }
        }
        (y, oh, ow)
    }
    #[allow(clippy::too_many_arguments)]
    fn backward(&self, p: &[f32], g: &mut [f32], col: &[f32], dy: &[f32], h: usize, w: usize, need_dx: bool) -> Vec<f32> {
        let (oh, ow) = self.out(h, w);
        let n = oh * ow;
        let ni = n as isize;
        let k = self.ci * self.kh * self.kw;
        let wt = &p[self.off..self.off + self.wlen()];
        unsafe { sgemm(self.co, n, k, 1.0, dy.as_ptr(), ni, 1, col.as_ptr(), 1, ni, 1.0, g[self.off..].as_mut_ptr(), k as isize, 1) };
        let bo = self.off + self.wlen();
        for c in 0..self.co {
            g[bo + c] += dy[c * n..(c + 1) * n].iter().sum::<f32>();
        }
        if !need_dx {
            return Vec::new();
        }
        let mut dcol = vec![0.0f32; k * n];
        unsafe { sgemm(k, self.co, n, 1.0, wt.as_ptr(), 1, k as isize, dy.as_ptr(), ni, 1, 0.0, dcol.as_mut_ptr(), ni, 1) };
        let mut dx = vec![0.0f32; self.ci * h * w];
        self.visit(h, w, |d, s| dx[s] += dcol[d]);
        dx
    }
}

#[derive(Clone, Debug)]
pub enum Layer {
    Conv(Conv),
    Relu,
    Pool(usize, usize),
    /// residual: masukan disimpan lalu dijumlahkan pada ResEnd
    ResBegin,
    ResEnd,
}

#[derive(Clone)]
pub struct Net {
    pub layers: Vec<Layer>,
    pub params: Vec<f32>,
}

struct Cache {
    h: usize,
    w: usize,
    col: Vec<f32>,
    idx: Vec<u32>,
    y: Vec<f32>,
}

const LEAK: f32 = 0.05;

impl Net {
    pub fn new(seed: u64) -> Net {
        let mut off = 0;
        let mut l = Vec::new();
        let mut conv = |ci, co, kh, kw, s, ph, pw| {
            let c = Conv { ci, co, kh, kw, s, ph, pw, off };
            off += c.nparams();
            Layer::Conv(c)
        };
        l.push(conv(1, 16, 5, 5, 2, 2, 2)); // 16 x W/2
        l.push(Layer::Relu);
        l.push(conv(16, 48, 3, 3, 1, 1, 1));
        l.push(Layer::Relu);
        l.push(Layer::Pool(2, 2)); // 8 x W/4
        l.push(conv(48, 96, 3, 3, 1, 1, 1));
        l.push(Layer::Relu);
        l.push(Layer::Pool(2, 1)); // 4
        l.push(conv(96, 128, 3, 3, 1, 1, 1));
        l.push(Layer::Relu);
        l.push(Layer::Pool(2, 1)); // 2
        l.push(conv(128, 192, 2, 3, 1, 0, 1)); // 1
        l.push(Layer::Relu);
        for _ in 0..2 {
            l.push(Layer::ResBegin);
            l.push(conv(192, 192, 1, 5, 1, 0, 2));
            l.push(Layer::Relu);
            l.push(Layer::ResEnd);
        }
        l.push(conv(192, num_classes(), 1, 1, 1, 0, 0));
        let mut net = Net { params: vec![0.0; off], layers: l };
        let mut s = seed | 1;
        let mut rnd = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f32 / (1u64 << 53) as f32
        };
        let convs = net.convs();
        for (i, c) in convs.iter().enumerate() {
            let fan = (c.ci * c.kh * c.kw) as f32;
            let gain = if i + 1 == convs.len() || c.ci == c.co { 1.0 } else { 2.0f32.sqrt() };
            for v in &mut net.params[c.off..c.off + c.wlen()] {
                let (a, b): (f32, f32) = (rnd().max(1e-7), rnd());
                *v = gain / fan.sqrt() * (-2.0 * a.ln()).sqrt() * (std::f32::consts::TAU * b).cos();
            }
        }
        net
    }
    fn convs(&self) -> Vec<Conv> {
        self.layers.iter().filter_map(|l| if let Layer::Conv(c) = l { Some(c.clone()) } else { None }).collect()
    }

    fn run(&self, x: &[f32], w: usize, mut caches: Option<&mut Vec<Cache>>) -> (Vec<f32>, usize) {
        let (mut cur, mut h, mut w) = (x.to_vec(), LINE_H, w);
        let mut scratch = Vec::new();
        let mut res: Vec<Vec<f32>> = Vec::new();
        for l in &self.layers {
            let mut cache = Cache { h, w, col: Vec::new(), idx: Vec::new(), y: Vec::new() };
            match l {
                Layer::Conv(c) => {
                    let (y, oh, ow) = c.forward(&self.params, &cur, h, w, &mut scratch);
                    if caches.is_some() {
                        cache.col = std::mem::take(&mut scratch);
                    }
                    (cur, h, w) = (y, oh, ow);
                }
                Layer::Relu => {
                    for v in &mut cur {
                        if *v < 0.0 {
                            *v *= LEAK;
                        }
                    }
                    if caches.is_some() {
                        cache.y = cur.clone();
                    }
                }
                Layer::Pool(ph, pw) => {
                    let c = cur.len() / (h * w);
                    let (oh, ow) = (h / ph, w / pw);
                    let mut y = vec![0.0; c * oh * ow];
                    let mut idx = vec![0u32; y.len()];
                    for ch in 0..c {
                        for oy in 0..oh {
                            for ox in 0..ow {
                                let (mut bi, mut bv) = (0, f32::MIN);
                                for dy in 0..*ph {
                                    for dx in 0..*pw {
                                        let i = ch * h * w + (oy * ph + dy) * w + ox * pw + dx;
                                        if cur[i] > bv {
                                            bv = cur[i];
                                            bi = i;
                                        }
                                    }
                                }
                                let o = ch * oh * ow + oy * ow + ox;
                                y[o] = bv;
                                idx[o] = bi as u32;
                            }
                        }
                    }
                    cache.idx = idx;
                    (cur, h, w) = (y, oh, ow);
                }
                Layer::ResBegin => res.push(cur.clone()),
                Layer::ResEnd => {
                    for (a, b) in cur.iter_mut().zip(res.pop().unwrap()) {
                        *a += b;
                    }
                }
            }
            if let Some(cs) = caches.as_deref_mut() {
                cs.push(cache);
            }
        }
        (cur, w)
    }

    /// logits C x T
    pub fn forward(&self, x: &[f32], w: usize) -> (Vec<f32>, usize) {
        self.run(x, w, None)
    }

    /// Satu sampel pelatihan; mengembalikan loss dan mengakumulasi gradien.
    pub fn train_sample(&self, x: &[f32], w: usize, target: &[usize], g: &mut [f32]) -> Option<f32> {
        let mut caches = Vec::new();
        let (logits, t) = self.run(x, w, Some(&mut caches));
        let (loss, mut d) = ctc(&logits, t, num_classes(), target)?;
        let scale = 1.0 / target.len().max(1) as f32;
        d.iter_mut().for_each(|v| *v *= scale);
        let mut res: Vec<Vec<f32>> = Vec::new();
        for (i, l) in self.layers.iter().enumerate().rev() {
            let c = &caches[i];
            match l {
                Layer::Conv(cv) => d = cv.backward(&self.params, g, &c.col, &d, c.h, c.w, i > 0),
                Layer::Relu => {
                    for (v, y) in d.iter_mut().zip(&c.y) {
                        if *y < 0.0 {
                            *v *= LEAK;
                        }
                    }
                }
                Layer::Pool(ph, pw) => {
                    let ch = d.len() / ((c.h / ph) * (c.w / pw));
                    let mut dx = vec![0.0; ch * c.h * c.w];
                    for (v, &ix) in d.iter().zip(&c.idx) {
                        dx[ix as usize] += v;
                    }
                    d = dx;
                }
                Layer::ResEnd => res.push(d.clone()),
                Layer::ResBegin => {
                    for (a, b) in d.iter_mut().zip(res.pop().unwrap()) {
                        *a += b;
                    }
                }
            }
        }
        Some(loss * scale)
    }

    /// Simpan sebagai f16 agar kecil.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut o = b"AIMOCR1\0".to_vec();
        o.extend((self.params.len() as u32).to_le_bytes());
        for v in &self.params {
            o.extend(f32_to_f16(*v).to_le_bytes());
        }
        o
    }
    pub fn from_bytes(b: &[u8]) -> Option<Net> {
        if b.len() < 12 || &b[..8] != b"AIMOCR1\0" {
            return None;
        }
        let mut net = Net::new(1);
        let n = u32::from_le_bytes(b[8..12].try_into().ok()?) as usize;
        if n != net.params.len() || b.len() < 12 + n * 2 {
            return None;
        }
        for (i, v) in net.params.iter_mut().enumerate() {
            *v = f16_to_f32(u16::from_le_bytes([b[12 + 2 * i], b[13 + 2 * i]]));
        }
        Some(net)
    }
}

fn f32_to_f16(v: f32) -> u16 {
    let b = v.to_bits();
    let s = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 0xff) as i32 - 127 + 15;
    if e <= 0 {
        return s | ((v.abs() * 16777216.0).round() as u16).min(0x400);
    }
    if e >= 31 {
        return s | 0x7bff;
    }
    s | ((e as u16) << 10) | ((b & 0x7fffff) >> 13) as u16
}
fn f16_to_f32(h: u16) -> f32 {
    let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = ((h >> 10) & 0x1f) as i32;
    let m = (h & 0x3ff) as f32;
    if e == 0 {
        s * m / 16777216.0
    } else {
        s * (1.0 + m / 1024.0) * 2f32.powi(e - 15)
    }
}

fn lse(a: f32, b: f32) -> f32 {
    if a == f32::NEG_INFINITY {
        return b;
    }
    if b == f32::NEG_INFINITY {
        return a;
    }
    let (m, n) = if a > b { (a, b) } else { (b, a) };
    m + (n - m).exp().ln_1p()
}

/// log-softmax per kolom waktu; C x T
pub fn log_softmax(logits: &[f32], t: usize, c: usize) -> Vec<f32> {
    let mut lp = vec![0.0; logits.len()];
    for x in 0..t {
        let mut m = f32::MIN;
        for k in 0..c {
            m = m.max(logits[k * t + x]);
        }
        let mut s = 0.0;
        for k in 0..c {
            s += (logits[k * t + x] - m).exp();
        }
        let z = m + s.ln();
        for k in 0..c {
            lp[k * t + x] = logits[k * t + x] - z;
        }
    }
    lp
}

/// Loss CTC dan gradien terhadap logits.
pub fn ctc(logits: &[f32], t: usize, c: usize, target: &[usize]) -> Option<(f32, Vec<f32>)> {
    let lp = log_softmax(logits, t, c);
    let m = 2 * target.len() + 1;
    let lab = |s: usize| if s % 2 == 0 { 0 } else { target[s / 2] };
    let ninf = f32::NEG_INFINITY;
    let mut a = vec![ninf; t * m];
    let mut b = vec![ninf; t * m];
    a[0] = lp[0];
    if m > 1 {
        a[1] = lp[lab(1) * t];
    }
    for x in 1..t {
        for s in 0..m {
            let mut v = a[(x - 1) * m + s];
            if s > 0 {
                v = lse(v, a[(x - 1) * m + s - 1]);
            }
            if s > 1 && s % 2 == 1 && lab(s) != lab(s - 2) {
                v = lse(v, a[(x - 1) * m + s - 2]);
            }
            if v != ninf {
                a[x * m + s] = v + lp[lab(s) * t + x];
            }
        }
    }
    let mut tot = a[(t - 1) * m + m - 1];
    b[(t - 1) * m + m - 1] = 0.0;
    if m > 1 {
        tot = lse(tot, a[(t - 1) * m + m - 2]);
        b[(t - 1) * m + m - 2] = 0.0;
    }
    if !tot.is_finite() {
        return None;
    }
    for x in (0..t - 1).rev() {
        for s in 0..m {
            let mut v = b[(x + 1) * m + s] + lp[lab(s) * t + x + 1];
            if s + 1 < m {
                v = lse(v, b[(x + 1) * m + s + 1] + lp[lab(s + 1) * t + x + 1]);
            }
            if s + 2 < m && s % 2 == 1 && lab(s) != lab(s + 2) {
                v = lse(v, b[(x + 1) * m + s + 2] + lp[lab(s + 2) * t + x + 1]);
            }
            b[x * m + s] = v;
        }
    }
    let mut g: Vec<f32> = lp.iter().map(|v| v.exp()).collect();
    for x in 0..t {
        for s in 0..m {
            let v = a[x * m + s] + b[x * m + s] - tot;
            if v > -30.0 {
                g[lab(s) * t + x] -= v.exp();
            }
        }
    }
    Some((-tot, g))
}

/// Dekode greedy; mengembalikan (karakter, keyakinan, posisi waktu).
pub fn decode(logits: &[f32], t: usize) -> Vec<(char, f32, usize)> {
    let c = num_classes();
    let cs = charset();
    let lp = log_softmax(logits, t, c);
    let mut out: Vec<(char, f32, usize)> = Vec::new();
    let mut prev = 0;
    for x in 0..t {
        let (mut bi, mut bv) = (0, f32::MIN);
        for k in 0..c {
            if lp[k * t + x] > bv {
                bv = lp[k * t + x];
                bi = k;
            }
        }
        if bi != 0 && bi != prev {
            out.push((cs[bi - 1], bv.exp(), x));
        } else if bi != 0 {
            if let Some(l) = out.last_mut() {
                l.1 = l.1.max(bv.exp());
            }
        }
        prev = bi;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gradcheck() {
        let mut net = Net::new(7);
        let w = 64;
        let x: Vec<f32> = (0..LINE_H * w).map(|i| ((i * 37 % 101) as f32) / 101.0 - 0.3).collect();
        let tg = [5usize, 9, 9, 30];
        let mut g = vec![0.0; net.params.len()];
        net.train_sample(&x, w, &tg, &mut g).unwrap();
        for c in net.convs() {
            for off in [c.off + 3, c.off + c.wlen() - 2, c.off + c.wlen()] {
                let e = 2e-3;
                let o = net.params[off];
                let mut d = vec![0.0; net.params.len()];
                net.params[off] = o + e;
                let a = net.train_sample(&x, w, &tg, &mut d).unwrap();
                net.params[off] = o - e;
                let b = net.train_sample(&x, w, &tg, &mut d).unwrap();
                net.params[off] = o;
                let num = (a - b) / (2.0 * e);
                assert!((num - g[off]).abs() < 0.02 + 0.15 * num.abs(), "{num} vs {} pada {off}", g[off]);
            }
        }
    }
}
