//! Titik sambung konverter. Konverter lain (Office, OCR, ...) kelak cukup
//! mengimplementasikan `Converter` dan didaftarkan di `all()`.
use crate::i18n::tr;
use crate::{assets::Assets, pdf};
use std::{fs, path::{Path, PathBuf}};

#[derive(Clone, Default)]
pub struct Job {
    pub input: PathBuf,
    /// folder tujuan berkas .md
    pub out_dir: PathBuf,
    /// akar proyek: `assets/` dibuat di sini
    pub root: PathBuf,
    pub pdf: pdf::Options,
}

#[derive(Debug, Default)]
pub struct Done {
    pub md: PathBuf,
    pub images: usize,
    pub warnings: Vec<String>,
}

pub trait Converter: Sync {
    fn name(&self) -> &'static str;
    fn extensions(&self) -> &'static [&'static str];
    /// Kembalikan (markdown, peringatan).
    fn convert(&self, job: &Job, assets: &mut Assets, progress: &mut dyn FnMut(usize, usize) -> bool) -> Result<(String, Vec<String>), String>;
}

struct Pdf;
impl Converter for Pdf {
    fn name(&self) -> &'static str {
        "PDF"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["pdf"]
    }
    fn convert(&self, job: &Job, assets: &mut Assets, progress: &mut dyn FnMut(usize, usize) -> bool) -> Result<(String, Vec<String>), String> {
        pdf::convert(&job.input, assets, &job.pdf, progress).map(|o| (o.markdown, o.warnings))
    }
}

pub fn all() -> &'static [&'static dyn Converter] {
    &[&Pdf]
}
pub fn find(p: &Path) -> Option<&'static dyn Converter> {
    let e = crate::assets::ext(p)?;
    all().iter().copied().find(|c| c.extensions().contains(&e.as_str()))
}

/// Nama .md yang belum dipakai.
fn free_md(dir: &Path, stem: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.md"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem}-{n}.md"));
        n += 1;
    }
    p
}

pub fn run(job: &Job, progress: &mut dyn FnMut(usize, usize) -> bool) -> Result<Done, String> {
    let c = find(&job.input).ok_or(tr("unsupported format"))?;
    let stem = job.input.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut a = Assets::new(&job.root, &job.out_dir, &stem);
    let (md, warnings) = c.convert(job, &mut a, progress)?;
    fs::create_dir_all(&job.out_dir).map_err(|e| e.to_string())?;
    let p = free_md(&job.out_dir, &stem);
    fs::write(&p, md).map_err(|e| e.to_string())?;
    Ok(Done { md: p, images: a.written.len(), warnings })
}
