//! Pemasangan dan penghapusan per pengguna, tanpa administrator.
//!
//! Aturan aman:
//! - isi payload diverifikasi SHA-256 sebelum dan sesudah ditulis;
//! - semua berkas ditulis dulu sebagai `.new`, baru ditukar; gagal di tengah = dikembalikan;
//! - penghapusan hanya menyentuh berkas yang tercatat di manifest, tidak pernah rekursif;
//! - dokumen dan pengaturan pengguna tidak disentuh kecuali diminta.
use aim_core::{
    i18n::{tr, trf},
    win,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const EXE: &str = "AllInMarkdown.exe";
pub const UNINST: &str = "uninstall.exe";
const MANIFEST: &str = "install.json";
const LINK: &str = "AllInMarkdown.lnk";
const UKEY: &str = "Microsoft\\Windows\\CurrentVersion\\Uninstall\\AllInMarkdown";
static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));

pub struct Item {
    pub name: String,
    pub hash: [u8; 32],
    pub data: Vec<u8>,
}

fn sha(b: &[u8]) -> [u8; 32] {
    let d = Sha256::digest(b);
    let mut o = [0; 32];
    o.copy_from_slice(&d[..]);
    o
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn payload() -> Result<Vec<Item>, String> {
    let bad = || tr("The installer is damaged; download it again.").to_string();
    let mut raw = Vec::new();
    flate2::read::DeflateDecoder::new(PAYLOAD).read_to_end(&mut raw).map_err(|_| bad())?;
    let mut v = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let take = |i: &mut usize, n: usize| -> Result<&[u8], String> {
            let s = raw.get(*i..i.checked_add(n).ok_or_else(bad)?).ok_or_else(bad)?;
            *i += n;
            Ok(s)
        };
        let n = u16::from_le_bytes(take(&mut i, 2)?.try_into().unwrap()) as usize;
        let name = String::from_utf8(take(&mut i, n)?.to_vec()).map_err(|_| bad())?;
        let len = u64::from_le_bytes(take(&mut i, 8)?.try_into().unwrap()) as usize;
        let mut hash = [0; 32];
        hash.copy_from_slice(take(&mut i, 32)?);
        let data = take(&mut i, len)?.to_vec();
        if sha(&data) != hash || !safe_rel(&name) {
            return Err(bad());
        }
        v.push(Item { name, hash, data });
    }
    if !v.iter().any(|x| x.name == EXE) {
        return Err(bad());
    }
    Ok(v)
}

/// Jalur relatif biasa saja: tanpa "..", akar, atau huruf drive.
pub fn safe_rel(s: &str) -> bool {
    let p = Path::new(s);
    !s.is_empty() && !s.contains(':') && p.components().all(|c| matches!(c, Component::Normal(_)))
}

pub fn default_dir() -> PathBuf {
    if let Some(d) = installed() {
        return d;
    }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("AllInMarkdown")
}

/// Folder pemasangan saat ini menurut registry.
pub fn installed() -> Option<PathBuf> {
    win::get(UKEY, "InstallLocation").map(PathBuf::from).filter(|d| d.join(MANIFEST).is_file())
}

pub fn check_dir(d: &Path) -> Result<(), String> {
    let bad = |m: &'static str| Err(tr(m).to_string());
    if !d.is_absolute() || d.components().any(|c| matches!(c, Component::ParentDir)) {
        return bad("Choose a full folder path.");
    }
    // butuh minimal dua tingkat di bawah drive, dan bukan folder sistem
    if d.components().filter(|c| matches!(c, Component::Normal(_))).count() < 2 {
        return bad("Choose a folder that is not directly on the drive root.");
    }
    let low = d.to_string_lossy().to_lowercase();
    if let Some(w) = std::env::var_os("WINDIR") {
        if low.starts_with(&w.to_string_lossy().to_lowercase()) {
            return bad("Choose a folder outside Windows.");
        }
    }
    if d.is_dir() && !d.join(MANIFEST).is_file() && fs::read_dir(d).map(|mut r| r.next().is_some()).unwrap_or(true) {
        return bad("That folder already contains other files. Choose an empty or new folder.");
    }
    Ok(())
}

/// Aplikasi sedang berjalan = EXE tidak bisa dibuka untuk ditulis.
pub fn running(dir: &Path) -> bool {
    let p = dir.join(EXE);
    p.is_file() && fs::OpenOptions::new().write(true).open(p).is_err()
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub dir: PathBuf,
    pub start_menu: bool,
    pub desktop: bool,
    pub assoc: bool,
    pub lang: String,
}

pub fn start_menu_dir() -> PathBuf {
    match win::sandbox() {
        Some(s) => s.join("StartMenu"),
        None => PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Microsoft\\Windows\\Start Menu\\Programs"),
    }
}
pub fn desktop_dir() -> Option<PathBuf> {
    if let Some(s) = win::sandbox() {
        return Some(s.join("Desktop"));
    }
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

pub fn shortcut(link: &Path, exe: &Path) -> Result<(), String> {
    use windows::{
        core::{Interface, HSTRING},
        Win32::{
            System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    if let Some(d) = link.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let run = || -> windows::core::Result<()> {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(exe.as_os_str()))?;
            l.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
            l.SetDescription(&HSTRING::from("AllInMarkdown - Markdown reader and editor"))?;
            if let Some(d) = exe.parent() {
                l.SetWorkingDirectory(&HSTRING::from(d.as_os_str()))?;
            }
            l.cast::<IPersistFile>()?.Save(&HSTRING::from(link.as_os_str()), true)
        };
        run().map_err(|e| e.message())
    }
}

/// Tukar berkas secara aman; mengembalikan daftar langkah untuk dibatalkan bila gagal.
struct Swap {
    done: Vec<(PathBuf, bool)>,
}
impl Swap {
    fn ext(p: &Path, e: &str) -> PathBuf {
        let mut n = p.file_name().unwrap_or_default().to_os_string();
        n.push(e);
        p.with_file_name(n)
    }
    fn stage(p: &Path, b: &[u8], hash: &[u8; 32]) -> Result<(), String> {
        let n = Self::ext(p, ".new");
        fs::write(&n, b).map_err(|e| trf("Could not write {0}: {1}", &[&p.display(), &e]))?;
        let back = fs::read(&n).map_err(|e| e.to_string())?;
        if &sha(&back) != hash {
            let _ = fs::remove_file(&n);
            return Err(trf("{0} was changed while it was being written (antivirus?)", &[&p.display()]));
        }
        Ok(())
    }
    fn commit(&mut self, p: &Path) -> Result<(), String> {
        let (n, o) = (Self::ext(p, ".new"), Self::ext(p, ".old"));
        let had = p.exists();
        let err = |e: std::io::Error| trf("Could not write {0}: {1}", &[&p.display(), &e]);
        if had {
            let _ = fs::remove_file(&o);
            fs::rename(p, &o).map_err(err)?;
        }
        if let Err(e) = fs::rename(&n, p) {
            if had {
                let _ = fs::rename(&o, p);
            }
            return Err(err(e));
        }
        self.done.push((p.to_path_buf(), had));
        Ok(())
    }
    fn rollback(self) {
        for (p, had) in self.done.into_iter().rev() {
            let _ = fs::remove_file(&p);
            if had {
                let _ = fs::rename(Self::ext(&p, ".old"), &p);
            }
        }
    }
    fn finish(self) {
        for (p, had) in self.done {
            if had {
                let _ = fs::remove_file(Self::ext(&p, ".old"));
            }
        }
    }
}

pub fn install(plan: &Plan, step: &mut dyn FnMut(f32, &str)) -> Result<Vec<String>, String> {
    step(0.0, tr("Checking the files…"));
    let items = payload()?;
    check_dir(&plan.dir)?;
    if running(&plan.dir) {
        return Err(tr("AllInMarkdown is running. Close it and try again.").into());
    }
    let mut warn = Vec::new();
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut files: Vec<(String, [u8; 32], Vec<u8>)> = items.into_iter().map(|i| (i.name, i.hash, i.data)).collect();
    let own = fs::read(&me).map_err(|e| e.to_string())?;
    files.push((UNINST.into(), sha(&own), own));

    fs::create_dir_all(&plan.dir).map_err(|e| trf("Could not write {0}: {1}", &[&plan.dir.display(), &e]))?;
    // terjemahan yang sudah disunting pengguna dipertahankan
    let old = read_manifest(&plan.dir);
    files.retain(|(n, _, _)| {
        let p = plan.dir.join(n);
        let edited = n.starts_with("translate/") && fs::read(&p).ok().map(|b| old.iter().any(|o| &o.0 == n && o.1 != hex(&sha(&b)))).unwrap_or(false);
        if edited {
            warn.push(trf("{0} was edited by you and was kept", &[n]));
        }
        !edited
    });
    let total = files.len() as f32 * 2.0;
    let mut staged = Vec::new();
    let clean = |v: &Vec<PathBuf>| v.iter().for_each(|p| drop(fs::remove_file(Swap::ext(p, ".new"))));
    for (k, (n, h, b)) in files.iter().enumerate() {
        step(0.05 + 0.75 * k as f32 / total, n);
        let p = plan.dir.join(n);
        let r = p.parent().map(fs::create_dir_all).unwrap_or(Ok(())).map_err(|e| e.to_string()).and_then(|_| Swap::stage(&p, b, h));
        staged.push(p);
        if let Err(e) = r {
            clean(&staged);
            return Err(e);
        }
    }
    let mut sw = Swap { done: vec![] };
    for (k, p) in staged.iter().enumerate() {
        step(0.05 + 0.75 * (files.len() + k) as f32 / total, &p.file_name().unwrap_or_default().to_string_lossy());
        if let Err(e) = sw.commit(p) {
            sw.rollback();
            clean(&staged);
            return Err(e);
        }
    }

    step(0.85, tr("Creating shortcuts…"));
    let exe = plan.dir.join(EXE);
    let mut links = Vec::new();
    let mut want = Vec::new();
    if plan.start_menu {
        want.push(start_menu_dir().join(LINK));
    }
    if plan.desktop {
        want.extend(desktop_dir().map(|d| d.join(LINK)));
    }
    // shortcut lama yang tidak lagi diminta
    for l in read_links(&plan.dir) {
        if !want.contains(&l) {
            let _ = fs::remove_file(l);
        }
    }
    for l in want {
        match shortcut(&l, &exe) {
            Ok(_) => links.push(l),
            Err(e) => warn.push(trf("Could not create the shortcut {0}: {1}", &[&l.display(), &e])),
        }
    }
    // manifest: berkas kita beserta hash, dan shortcut
    let mut list = old;
    for (n, h, _) in &files {
        list.retain(|o| &o.0 != n);
        list.push((n.clone(), hex(h)));
    }
    let m = serde_json::json!({
        "app": "AllInMarkdown", "version": VERSION,
        "files": list.iter().map(|(n, h)| serde_json::json!({"name": n, "sha256": h})).collect::<Vec<_>>(),
        "links": links.iter().map(|l| l.display().to_string()).collect::<Vec<_>>(),
    });
    let saved = serde_json::to_vec_pretty(&m).map_err(|e| e.to_string()).and_then(|b| fs::write(plan.dir.join(MANIFEST), b).map_err(|e| e.to_string()));
    if let Err(e) = saved {
        links.iter().for_each(|l| drop(fs::remove_file(l)));
        sw.rollback();
        return Err(e);
    }
    sw.finish();

    step(0.92, tr("Registering…"));
    let un = plan.dir.join(UNINST);
    let size = files.iter().map(|f| f.2.len()).sum::<usize>() / 1024;
    let mut ok = true;
    for (k, v) in [
        ("DisplayName", "AllInMarkdown".to_string()),
        ("DisplayVersion", VERSION.into()),
        ("Publisher", "Pandu Studio".into()),
        ("DisplayIcon", format!("\"{}\",0", exe.display())),
        ("InstallLocation", plan.dir.display().to_string()),
        ("UninstallString", format!("\"{}\" --uninstall", un.display())),
        ("QuietUninstallString", format!("\"{}\" --uninstall --silent", un.display())),
        ("URLInfoAbout", "https://github.com/piterpicek".into()),
    ] {
        ok &= win::set(UKEY, k, &v);
    }
    ok &= win::set_dword(UKEY, "NoModify", 1) && win::set_dword(UKEY, "NoRepair", 1) && win::set_dword(UKEY, "EstimatedSize", size as u32);
    if plan.assoc {
        ok &= win::register(&exe);
    }
    if !ok {
        warn.push(tr("Could not change the registry").into());
    }
    // bahasa awal hanya bila belum ada pengaturan
    let data = data_dir();
    let s = data.join("settings.json");
    if !s.exists() && (plan.lang == "en" || plan.lang == "id") {
        let _ = fs::create_dir_all(&data);
        let _ = fs::write(s, format!("{{\n  \"ver\": 2,\n  \"lang\": \"{}\"\n}}\n", plan.lang));
    }
    step(1.0, tr("Done"));
    Ok(warn)
}

pub fn data_dir() -> PathBuf {
    match win::sandbox() {
        Some(s) => s.join("Data"),
        None => PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("AllInMarkdown"),
    }
}

/// (nama, sha256)
fn read_manifest(dir: &Path) -> Vec<(String, String)> {
    let v: serde_json::Value = fs::read(dir.join(MANIFEST)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v["files"].as_array().into_iter().flatten().filter_map(|f| Some((f["name"].as_str()?.to_string(), f["sha256"].as_str()?.to_string()))).filter(|f| safe_rel(&f.0)).collect()
}
pub fn read_links(dir: &Path) -> Vec<PathBuf> {
    let v: serde_json::Value = fs::read(dir.join(MANIFEST)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v["links"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(PathBuf::from)).filter(|p| p.file_name().map(|n| n == LINK).unwrap_or(false)).collect()
}

pub fn uninstall(dir: &Path, wipe_data: bool, step: &mut dyn FnMut(f32, &str)) -> Result<Vec<String>, String> {
    let list = read_manifest(dir);
    if list.is_empty() {
        return Err(tr("No AllInMarkdown installation was found.").into());
    }
    if running(dir) {
        return Err(tr("AllInMarkdown is running. Close it and try again.").into());
    }
    let mut warn = Vec::new();
    for l in read_links(dir) {
        let _ = fs::remove_file(l);
    }
    let exe = dir.join(EXE);
    if win::registered_exe().map(|r| win::same_file(&r, &exe)).unwrap_or(false) && !win::unregister() {
        warn.push(tr("Could not change the registry").into());
    }
    let n = list.len() as f32;
    for (k, (name, hash)) in list.iter().enumerate() {
        step(0.1 + 0.8 * k as f32 / n, name);
        let p = dir.join(name);
        let Ok(b) = fs::read(&p) else { continue };
        // terjemahan yang disunting pengguna tidak dihapus
        if name.starts_with("translate/") && &hex(&sha(&b)) != hash {
            warn.push(trf("{0} was edited by you and was kept", &[name]));
            continue;
        }
        // uninstall.exe asli mungkin masih menutup: coba ulang sebentar
        let mut r = fs::remove_file(&p);
        for _ in 0..25 {
            if r.is_ok() || name != UNINST {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
            r = fs::remove_file(&p);
        }
        if let Err(e) = r {
            warn.push(trf("Could not delete {0}: {1}", &[&p.display(), &e]));
        }
    }
    let _ = fs::remove_file(dir.join(MANIFEST));
    // remove_dir gagal dengan sendirinya bila folder tidak kosong
    let _ = fs::remove_dir(dir.join("translate"));
    let _ = fs::remove_dir(dir);
    win::delete_tree(UKEY);
    if wipe_data {
        let d = data_dir();
        for f in ["settings.json", "instance.lock"] {
            let _ = fs::remove_file(d.join(f));
        }
        for e in fs::read_dir(d.join("backup")).into_iter().flatten().flatten() {
            if e.path().extension().map(|x| x == "txt").unwrap_or(false) {
                let _ = fs::remove_file(e.path());
            }
        }
        let _ = fs::remove_dir(d.join("backup"));
        let _ = fs::remove_dir(d);
    }
    step(1.0, tr("Done"));
    Ok(warn)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        for (s, ok) in [("a.exe", true), ("translate/en.json", true), ("../x", false), ("/x", false), ("C:\\x", false), ("a/../../b", false), ("", false), ("a:b", false)] {
            assert_eq!(safe_rel(s), ok, "{s}");
        }
        assert!(check_dir(Path::new("relatif")).is_err());
        assert!(check_dir(Path::new("C:\\x")).is_err());
        assert!(check_dir(Path::new("C:\\Windows\\aim")).is_err());
        assert!(check_dir(&std::env::temp_dir()).is_err(), "folder berisi");
        assert!(check_dir(&std::env::temp_dir().join("aim-belum-ada")).is_ok());
    }
    #[test]
    fn swap_rollback() {
        let d = std::env::temp_dir().join(format!("aim-swap-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a"), d.join("b"));
        fs::write(&a, "lama").unwrap();
        Swap::stage(&a, b"baru", &sha(b"baru")).unwrap();
        Swap::stage(&b, b"baru", &sha(b"baru")).unwrap();
        assert!(Swap::stage(&d.join("c"), b"x", &sha(b"y")).is_err());
        let mut s = Swap { done: vec![] };
        s.commit(&a).unwrap();
        s.commit(&b).unwrap();
        assert!(s.commit(&d.join("tanpa-new")).is_err());
        s.rollback();
        assert_eq!(fs::read(&a).unwrap(), b"lama");
        assert!(!b.exists());
        fs::remove_dir_all(&d).unwrap();
    }
}
