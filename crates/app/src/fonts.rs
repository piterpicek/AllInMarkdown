//! Pilihan font. Hanya font yang benar-benar terpasang yang ditawarkan.
//! Huruf yang tidak dimiliki font (Korea, Tionghoa, Jepang, Arab, Thai, ...) diambil
//! otomatis dari font sistem.
use std::path::PathBuf;

pub struct Family {
    pub name: &'static str,
    /// biasa, tebal, miring, tebal miring
    pub files: [&'static str; 4],
}
const fn f(name: &'static str, r: &'static str, b: &'static str, i: &'static str, z: &'static str) -> Family {
    Family { name, files: [r, b, i, z] }
}

/// Font bacaan (tampilan jadi).
pub static READ: [Family; 13] = [
    f("Segoe UI", "segoeui.ttf", "segoeuib.ttf", "segoeuii.ttf", "segoeuiz.ttf"),
    f("Arial", "arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"),
    f("Bahnschrift", "bahnschrift.ttf", "", "", ""),
    f("Calibri", "calibri.ttf", "calibrib.ttf", "calibrii.ttf", "calibriz.ttf"),
    f("Cambria", "cambria.ttc", "cambriab.ttf", "cambriai.ttf", "cambriaz.ttf"),
    f("Candara", "Candara.ttf", "Candarab.ttf", "Candarai.ttf", "Candaraz.ttf"),
    f("Comic Sans MS", "comic.ttf", "comicbd.ttf", "comici.ttf", "comicz.ttf"),
    f("Constantia", "constan.ttf", "constanb.ttf", "constani.ttf", "constanz.ttf"),
    f("Georgia", "georgia.ttf", "georgiab.ttf", "georgiai.ttf", "georgiaz.ttf"),
    f("Tahoma", "tahoma.ttf", "tahomabd.ttf", "", ""),
    f("Times New Roman", "times.ttf", "timesbd.ttf", "timesi.ttf", "timesbi.ttf"),
    f("Trebuchet MS", "trebuc.ttf", "trebucbd.ttf", "trebucit.ttf", "trebucbi.ttf"),
    f("Verdana", "verdana.ttf", "verdanab.ttf", "verdanai.ttf", "verdanaz.ttf"),
];

/// Font editor (lebar tetap).
pub static MONO: [Family; 12] = [
    f("Consolas", "consola.ttf", "consolab.ttf", "consolai.ttf", "consolaz.ttf"),
    f("Courier New", "cour.ttf", "courbd.ttf", "couri.ttf", "courbi.ttf"),
    f("Cascadia Mono", "CascadiaMono.ttf", "", "", ""),
    f("Cascadia Code", "CascadiaCode.ttf", "", "", ""),
    f("Lucida Console", "lucon.ttf", "", "", ""),
    f("JetBrains Mono", "JetBrainsMono-Regular.ttf", "JetBrainsMono-Bold.ttf", "JetBrainsMono-Italic.ttf", ""),
    f("Fira Code", "FiraCode-Regular.ttf", "FiraCode-Bold.ttf", "", ""),
    f("Source Code Pro", "SourceCodePro-Regular.ttf", "SourceCodePro-Bold.ttf", "", ""),
    f("Ubuntu Mono", "UbuntuMono[wght].ttf", "", "", ""),
    f("DejaVu Sans Mono", "DejaVuSansMono.ttf", "DejaVuSansMono-Bold.ttf", "", ""),
    f("Hack", "Hack-Regular.ttf", "Hack-Bold.ttf", "", ""),
    f("MS Gothic", "msgothic.ttc", "", "", ""),
];

/// Berkas pada sistem lain, "nama#indeks" untuk koleksi .ttc.
#[cfg(target_os = "macos")]
const ALIAS: &[(&str, &str)] = &[
    ("segoeui.ttf", "HelveticaNeue.ttc#0"), ("segoeuib.ttf", "HelveticaNeue.ttc#1"), ("segoeuii.ttf", "HelveticaNeue.ttc#2"), ("segoeuiz.ttf", "HelveticaNeue.ttc#3"),
    ("seguisym.ttf", "Apple Symbols.ttf"),
    ("consola.ttf", "Menlo.ttc#0"), ("consolab.ttf", "Menlo.ttc#1"), ("consolai.ttf", "Menlo.ttc#2"), ("consolaz.ttf", "Menlo.ttc#3"),
    ("cour.ttf", "Courier New.ttf"), ("courbd.ttf", "Courier New Bold.ttf"), ("couri.ttf", "Courier New Italic.ttf"), ("courbi.ttf", "Courier New Bold Italic.ttf"),
    ("arial.ttf", "Arial.ttf"), ("arialbd.ttf", "Arial Bold.ttf"), ("ariali.ttf", "Arial Italic.ttf"), ("arialbi.ttf", "Arial Bold Italic.ttf"),
    ("georgia.ttf", "Georgia.ttf"), ("georgiab.ttf", "Georgia Bold.ttf"), ("georgiai.ttf", "Georgia Italic.ttf"), ("georgiaz.ttf", "Georgia Bold Italic.ttf"),
    ("times.ttf", "Times New Roman.ttf"), ("timesbd.ttf", "Times New Roman Bold.ttf"), ("timesi.ttf", "Times New Roman Italic.ttf"), ("timesbi.ttf", "Times New Roman Bold Italic.ttf"),
    ("verdana.ttf", "Verdana.ttf"), ("verdanab.ttf", "Verdana Bold.ttf"), ("verdanai.ttf", "Verdana Italic.ttf"), ("verdanaz.ttf", "Verdana Bold Italic.ttf"),
    ("trebuc.ttf", "Trebuchet MS.ttf"), ("trebucbd.ttf", "Trebuchet MS Bold.ttf"), ("trebucit.ttf", "Trebuchet MS Italic.ttf"), ("trebucbi.ttf", "Trebuchet MS Bold Italic.ttf"),
    ("tahoma.ttf", "Tahoma.ttf"), ("tahomabd.ttf", "Tahoma Bold.ttf"), ("comic.ttf", "Comic Sans MS.ttf"), ("comicbd.ttf", "Comic Sans MS Bold.ttf"),
];
#[cfg(all(unix, not(target_os = "macos")))]
const ALIAS: &[(&str, &str)] = &[
    ("segoeui.ttf", "NotoSans-Regular.ttf|DejaVuSans.ttf|LiberationSans-Regular.ttf|Roboto-Regular.ttf"),
    ("segoeuib.ttf", "NotoSans-Bold.ttf|DejaVuSans-Bold.ttf|LiberationSans-Bold.ttf|Roboto-Bold.ttf"),
    ("segoeuii.ttf", "NotoSans-Italic.ttf|DejaVuSans-Oblique.ttf|LiberationSans-Italic.ttf|Roboto-Italic.ttf"),
    ("segoeuiz.ttf", "NotoSans-BoldItalic.ttf|DejaVuSans-BoldOblique.ttf|LiberationSans-BoldItalic.ttf|Roboto-BoldItalic.ttf"),
    ("seguisym.ttf", "DejaVuSans.ttf|NotoSansSymbols2-Regular.ttf"),
    ("consola.ttf", "DejaVuSansMono.ttf|NotoSansMono-Regular.ttf|LiberationMono-Regular.ttf"),
    ("consolab.ttf", "DejaVuSansMono-Bold.ttf|NotoSansMono-Bold.ttf|LiberationMono-Bold.ttf"),
    ("cour.ttf", "LiberationMono-Regular.ttf"), ("courbd.ttf", "LiberationMono-Bold.ttf"), ("couri.ttf", "LiberationMono-Italic.ttf"), ("courbi.ttf", "LiberationMono-BoldItalic.ttf"),
    ("arial.ttf", "LiberationSans-Regular.ttf"), ("arialbd.ttf", "LiberationSans-Bold.ttf"), ("ariali.ttf", "LiberationSans-Italic.ttf"), ("arialbi.ttf", "LiberationSans-BoldItalic.ttf"),
    ("times.ttf", "LiberationSerif-Regular.ttf"), ("timesbd.ttf", "LiberationSerif-Bold.ttf"), ("timesi.ttf", "LiberationSerif-Italic.ttf"), ("timesbi.ttf", "LiberationSerif-BoldItalic.ttf"),
];
#[cfg(windows)]
const ALIAS: &[(&str, &str)] = &[];

fn dirs() -> Vec<PathBuf> {
    let h = aim_core::platform::home();
    if cfg!(windows) {
        let e = |k: &str| PathBuf::from(std::env::var_os(k).unwrap_or_default());
        vec![e("WINDIR").join("Fonts"), e("LOCALAPPDATA").join("Microsoft\\Windows\\Fonts")]
    } else if cfg!(target_os = "macos") {
        vec!["/System/Library/Fonts".into(), "/System/Library/Fonts/Supplemental".into(), "/Library/Fonts".into(), h.join("Library/Fonts")]
    } else {
        vec!["/usr/share/fonts".into(), "/usr/local/share/fonts".into(), h.join(".local/share/fonts"), h.join(".fonts")]
    }
}

/// Nama berkas (huruf kecil) -> jalur; dibaca sekali.
fn index() -> &'static std::collections::HashMap<String, PathBuf> {
    static I: std::sync::OnceLock<std::collections::HashMap<String, PathBuf>> = std::sync::OnceLock::new();
    I.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        for d in dirs() {
            let mut add = |p: &std::path::Path| {
                if let Some(n) = p.file_name() {
                    m.entry(n.to_string_lossy().to_lowercase()).or_insert_with(|| p.to_path_buf());
                }
            };
            if cfg!(target_os = "linux") {
                // font Linux tersebar di subfolder
                aim_core::assets::walk(&d, &mut add);
            } else {
                for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    add(&e.path());
                }
            }
        }
        m
    })
}

/// (jalur, indeks dalam koleksi)
fn find(file: &str) -> Option<(PathBuf, u32)> {
    if file.is_empty() {
        return None;
    }
    let names = ALIAS.iter().find(|a| a.0 == file).map(|a| a.1).unwrap_or(file);
    names.split('|').find_map(|n| {
        let (n, i) = n.split_once('#').unwrap_or((n, "0"));
        Some((index().get(&n.to_lowercase())?.clone(), i.parse().unwrap_or(0)))
    })
}
pub fn read(file: &str) -> Option<(Vec<u8>, u32)> {
    let (p, i) = find(file)?;
    Some((std::fs::read(p).ok()?, i))
}
/// Nama font sebagaimana dikenal di sistem ini.
pub fn label(name: &'static str) -> &'static str {
    match name {
        "Segoe UI" if cfg!(target_os = "macos") => "Helvetica Neue",
        "Consolas" if cfg!(target_os = "macos") => "Menlo",
        "Segoe UI" if cfg!(target_os = "linux") => "Sans (default)",
        "Consolas" if cfg!(target_os = "linux") => "Monospace (default)",
        "Arial" if cfg!(target_os = "linux") => "Liberation Sans",
        "Courier New" if cfg!(target_os = "linux") => "Liberation Mono",
        "Times New Roman" if cfg!(target_os = "linux") => "Liberation Serif",
        n => n,
    }
}
pub fn installed(list: &'static [Family]) -> Vec<&'static str> {
    list.iter().filter(|x| find(x.files[0]).is_some()).map(|x| x.name).collect()
}
pub fn get<'a>(list: &'a [Family], name: &str) -> &'a Family {
    list.iter().find(|x| x.name == name && find(x.files[0]).is_some()).unwrap_or(&list[0])
}

/// Tinggi naik (ascent) relatif terhadap ukuran huruf.
pub fn ascent_at(b: &[u8], index: u32) -> Option<f32> {
    let u16a = |o: usize| b.get(o..o + 2).map(|x| u16::from_be_bytes([x[0], x[1]]));
    let u32a = |o: usize| b.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let base = if b.get(..4)? == b"ttcf" { u32a(12 + 4 * index as usize)? } else { 0 };
    let n = u16a(base + 4)? as usize;
    let table = |tag: &[u8]| (0..n).find_map(|i| if b.get(base + 12 + i * 16..base + 16 + i * 16)? == tag { u32a(base + 12 + i * 16 + 8) } else { None });
    let upem = u16a(table(b"head")? + 18)? as f32;
    let hhea = table(b"hhea")?;
    let mut a = u16a(hhea + 4)? as i16 as f32;
    if let Some(os2) = table(b"OS/2") {
        // USE_TYPO_METRICS
        if u16a(os2 + 62)? & 0x80 != 0 {
            a = u16a(os2 + 68)? as i16 as f32;
        }
    }
    (upem > 0.0 && a > 0.0).then_some(a / upem)
}
