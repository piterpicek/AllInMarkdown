use aim_core::{convert, pdf};
use std::path::PathBuf;

fn main() {
    let mut a = std::env::args().skip(1);
    let (mut input, mut out, mut opt) = (None, None, pdf::Options::default());
    while let Some(k) = a.next() {
        match k.as_str() {
            "-o" => out = a.next().map(PathBuf::from),
            "--pages" => opt.pages = pdf::parse_pages(&a.next().unwrap_or_default()).unwrap_or_else(|e| die(&e)),
            "--password" => opt.password = a.next(),
            "--page-breaks" => opt.page_breaks = true,
            "--keep-headers" => opt.drop_headers = false,
            "--no-images" => opt.images = false,
            _ => input = Some(PathBuf::from(k)),
        }
    }
    let Some(input) = input else { die("usage: allinmd-cli <file.pdf> [-o folder] [--pages 1-3] [--password x] [--page-breaks] [--keep-headers] [--no-images]") };
    let out = out.unwrap_or_else(|| input.parent().map(|p| p.to_path_buf()).unwrap_or_default());
    let job = convert::Job { input, root: out.clone(), out_dir: out, pdf: opt };
    match convert::run(&job, &mut |_, _| true) {
        Ok(d) => {
            println!("{} ({} new images)", d.md.display(), d.images);
            d.warnings.iter().for_each(|w| eprintln!("warning: {w}"));
        }
        Err(e) => die(&e),
    }
}
fn die(m: &str) -> ! {
    eprintln!("{m}");
    std::process::exit(1)
}
