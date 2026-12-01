//! ocr-train <menit> [keluaran] [thread] [lr] [--preview]
mod gen;
use aim_ocr::nn::{charset, decode, Net};
use gen::{Gen, Rng};
use rayon::prelude::*;
use std::time::Instant;

fn label(t: &str, cs: &[char]) -> Vec<usize> {
    t.chars().map(|c| cs.iter().position(|k| *k == c).unwrap() + 1).collect()
}
fn edit(a: &[char], b: &[char]) -> usize {
    let mut p: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut d = p[0];
        p[0] = i;
        for j in 1..=b.len() {
            let t = p[j];
            p[j] = (d + (a[i - 1] != b[j - 1]) as usize).min(t + 1).min(p[j - 1] + 1);
            d = t;
        }
    }
    p[b.len()]
}
fn eval(net: &Net, g: &Gen, n: usize) -> f32 {
    let r: Vec<(usize, usize, String, String)> = (0..n)
        .into_par_iter()
        .map(|i| {
            let (x, w, t) = g.sample(&mut Rng(987654321 + i as u64 * 7919));
            let (l, tt) = net.forward(&x, w);
            let s: String = decode(&l, tt).iter().map(|c| c.0).collect();
            let a: Vec<char> = t.chars().collect();
            let b: Vec<char> = s.chars().collect();
            (edit(&a, &b), a.len(), t, s)
        })
        .collect();
    for x in r.iter().take(6) {
        println!("   [{}] -> [{}]", x.2, x.3);
    }
    r.iter().map(|x| x.0).sum::<usize>() as f32 / r.iter().map(|x| x.1).sum::<usize>() as f32
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let minutes: f32 = a.get(1).and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let out = a.get(2).cloned().unwrap_or("crates/ocr/model/line.bin".into());
    let threads: usize = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(0);
    let lr_max: f32 = a.get(4).and_then(|v| v.parse().ok()).unwrap_or(1.5e-3);
    rayon::ThreadPoolBuilder::new().num_threads(threads).build_global().unwrap();
    let g = Gen::new();
    let cs = charset();
    println!("font: {}  kelas: {}", g.fonts.len(), cs.len() + 1);
    if a.iter().any(|x| x == "--preview") {
        let mut sheet = image::GrayImage::new(900, 34 * 24);
        for i in 0..24u64 {
            let (x, w, t) = g.sample(&mut Rng(i));
            for (j, v) in x.iter().enumerate() {
                sheet.put_pixel((j % w) as u32, (j / w) as u32 + 34 * i as u32, image::Luma([(128.0 - v * 40.0).clamp(0.0, 255.0) as u8]));
            }
            println!("{i} {t}");
        }
        sheet.save(&out).unwrap();
        return;
    }
    let full = format!("{out}.f32");
    let mut net = Net::new(42);
    let mut resumed = false;
    if let Ok(b) = std::fs::read(&full) {
        if b.len() == net.params.len() * 4 {
            for (p, c) in net.params.iter_mut().zip(b.chunks(4)) {
                *p = f32::from_le_bytes(c.try_into().unwrap());
            }
            resumed = true;
        }
    }
    let n = net.params.len();
    println!("parameter: {n} lanjut: {resumed}");
    let (mut m, mut v) = (vec![0.0f32; n], vec![0.0f32; n]);
    const BATCH: usize = 32;
    let t0 = Instant::now();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
    let (mut step, mut avg, mut seen) = (0u64, 0.0f32, 0usize);
    let mut last_save = Instant::now();
    let save = |net: &Net| {
        std::fs::write(&out, net.to_bytes()).unwrap();
        std::fs::write(&full, net.params.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    };
    loop {
        let frac = t0.elapsed().as_secs_f32() / (minutes * 60.0);
        if frac >= 1.0 {
            break;
        }
        let parts: Vec<(Vec<f32>, f32, usize)> = (0..BATCH)
            .into_par_iter()
            .fold_chunks(4, || (vec![0.0f32; n], 0.0f32, 0usize), |(mut gr, l, c), i| {
                let (x, w, t) = g.sample(&mut Rng(seed ^ (step * BATCH as u64 + i as u64).wrapping_mul(0xA24BAED4963EE407)));
                match net.train_sample(&x, w, &label(&t, &cs), &mut gr) {
                    Some(k) => (gr, l + k, c + 1),
                    None => (gr, l, c),
                }
            })
            .collect();
        let mut it = parts.into_iter();
        let (mut gr, mut loss, mut cnt) = it.next().unwrap();
        for p in it {
            gr.iter_mut().zip(&p.0).for_each(|(x, y)| *x += y);
            loss += p.1;
            cnt += p.2;
        }
        let k = 1.0 / cnt.max(1) as f32;
        let norm = gr.iter().map(|x| x * x).sum::<f32>().sqrt() * k;
        step += 1;
        if !norm.is_finite() {
            println!("gradien tak hingga, lewati");
            continue;
        }
        let clip = k * (1.0f32).min(2.0 / norm);
        let warm = (step as f32 / 300.0).min(1.0);
        let lr = lr_max * warm * (0.5 + 0.5 * (frac * std::f32::consts::PI).cos()).max(0.01);
        let (b1, b2) = (0.9f32, 0.999f32);
        let (c1, c2) = (1.0 - b1.powi(step.min(10000) as i32), 1.0 - b2.powi(step.min(100000) as i32));
        for i in 0..n {
            let gi = gr[i] * clip;
            m[i] = b1 * m[i] + (1.0 - b1) * gi;
            v[i] = b2 * v[i] + (1.0 - b2) * gi * gi;
            net.params[i] -= lr * ((m[i] / c1) / ((v[i] / c2).sqrt() + 1e-8) + 1e-4 * net.params[i]);
        }
        avg = if step == 1 { loss * k } else { 0.98 * avg + 0.02 * loss * k };
        seen += cnt;
        if step % 100 == 0 {
            println!("{step} loss {avg:.4} lr {lr:.5} |g| {norm:.2} {:.0} baris/dtk {:.1} mnt", seen as f32 / t0.elapsed().as_secs_f32(), t0.elapsed().as_secs_f32() / 60.0);
        }
        if last_save.elapsed().as_secs() > 180 {
            last_save = Instant::now();
            println!(" CER {:.4}", eval(&net, &g, 400));
            save(&net);
        }
    }
    save(&net);
    println!("selesai CER {:.4}", eval(&net, &g, 1500));
}
