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

fn dirs() -> [PathBuf; 2] {
    let e = |k: &str| PathBuf::from(std::env::var_os(k).unwrap_or_default());
    [e("WINDIR").join("Fonts"), e("LOCALAPPDATA").join("Microsoft\\Windows\\Fonts")]
}
fn find(file: &str) -> Option<PathBuf> {
    if file.is_empty() {
        return None;
    }
    dirs().into_iter().map(|d| d.join(file)).find(|p| p.is_file())
}
pub fn read(file: &str) -> Option<Vec<u8>> {
    std::fs::read(find(file)?).ok()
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
pub fn ascent(b: &[u8]) -> Option<f32> {
    ascent_at(b, 0)
}
