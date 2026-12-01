//! Mesin OCR mandiri AllInMarkdown: analisis layout + pengenal baris CTC, murni Rust.
pub mod nn;

/// Nol-kan latar dan samakan simpangan baku; tinta = nilai positif.
pub fn normalize(v: &mut [f32]) {
    let n = v.len().max(1) as f32;
    let mean = v.iter().sum::<f32>() / n;
    let sd = (v.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / n).sqrt().max(0.02);
    for x in v {
        *x = (*x - mean) / sd;
    }
}

/// Resampling: rata-rata area saat memperkecil, bilinear saat memperbesar.
#[allow(clippy::too_many_arguments)]
pub fn resample(im: &[f32], w: usize, h: usize, x0: f32, y0: f32, stepx: f32, stepy: f32, nw: usize, nh: usize, fill: f32) -> Vec<f32> {
    let weights = |o: f32, step: f32, n: usize| -> Vec<Vec<(i32, f32)>> {
        let s = step.max(1.0);
        (0..n)
            .map(|i| {
                let c = o + (i as f32 + 0.5) * step - 0.5;
                let (a, b) = ((c - s).floor() as i32, (c + s).ceil() as i32);
                let mut v: Vec<(i32, f32)> = (a..=b).map(|k| (k, (1.0 - (k as f32 - c).abs() / s).max(0.0))).filter(|k| k.1 > 0.0).collect();
                let z: f32 = v.iter().map(|k| k.1).sum();
                v.iter_mut().for_each(|k| k.1 /= z);
                v
            })
            .collect()
    };
    let wx = weights(x0, stepx, nw);
    let wy = weights(y0, stepy, nh);
    let lo = wy.first().map(|v| v[0].0).unwrap_or(0);
    let hi = wy.last().map(|v| v.last().unwrap().0).unwrap_or(0);
    let mut tmp = vec![fill; ((hi - lo + 1).max(1) as usize) * nw];
    for y in lo..=hi {
        if y < 0 || y >= h as i32 {
            continue;
        }
        let row = &im[y as usize * w..(y as usize + 1) * w];
        let dst = &mut tmp[(y - lo) as usize * nw..((y - lo) as usize + 1) * nw];
        for (d, k) in dst.iter_mut().zip(&wx) {
            *d = k.iter().map(|&(i, q)| if i < 0 || i >= w as i32 { fill * q } else { row[i as usize] * q }).sum();
        }
    }
    let mut out = vec![0.0; nw * nh];
    for (y, k) in wy.iter().enumerate() {
        for &(i, q) in k {
            let src = &tmp[(i - lo) as usize * nw..((i - lo) as usize + 1) * nw];
            for (d, s) in out[y * nw..(y + 1) * nw].iter_mut().zip(src) {
                *d += s * q;
            }
        }
    }
    out
}
