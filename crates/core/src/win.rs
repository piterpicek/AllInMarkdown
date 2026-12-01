//! Integrasi Windows tingkat pengguna (HKCU saja; tidak pernah butuh administrator).
use std::{
    ffi::{c_void, OsStr},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::OnceLock,
};

type Hkey = *mut c_void;
const HKCU: Hkey = 0x8000_0001u32 as i32 as isize as Hkey;

#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(h: Hkey, sub: *const u16, r: u32, class: *const u16, opt: u32, sam: u32, sec: *const c_void, out: *mut Hkey, disp: *mut u32) -> i32;
    fn RegSetValueExW(h: Hkey, name: *const u16, r: u32, ty: u32, data: *const u8, len: u32) -> i32;
    fn RegCloseKey(h: Hkey) -> i32;
    fn RegDeleteTreeW(h: Hkey, sub: *const u16) -> i32;
    fn RegDeleteKeyValueW(h: Hkey, sub: *const u16, name: *const u16) -> i32;
    fn RegGetValueW(h: Hkey, sub: *const u16, name: *const u16, flags: u32, ty: *mut u32, data: *mut c_void, len: *mut u32) -> i32;
}
#[link(name = "shlwapi")]
extern "system" {
    fn AssocQueryStringW(flags: u32, str_: u32, assoc: *const u16, extra: *const u16, out: *mut u16, len: *mut u32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn SHChangeNotify(ev: i32, flags: u32, a: *const c_void, b: *const c_void);
}

fn w(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

/// Akar kunci. AIM_SETUP_SANDBOX memindahkannya ke kunci uji terpisah.
pub fn sandbox() -> Option<&'static PathBuf> {
    static S: OnceLock<Option<PathBuf>> = OnceLock::new();
    S.get_or_init(|| std::env::var_os("AIM_SETUP_SANDBOX").map(PathBuf::from)).as_ref()
}
fn key(sub: &str) -> String {
    match sandbox() {
        Some(_) => format!("Software\\AllInMarkdownSetupTest\\{sub}"),
        None => format!("Software\\{sub}"),
    }
}

fn set_raw(sub: &str, name: &str, ty: u32, data: &[u8]) -> bool {
    unsafe {
        let mut h: Hkey = std::ptr::null_mut();
        // 0x20006 = KEY_WRITE
        if RegCreateKeyExW(HKCU, w(key(sub)).as_ptr(), 0, std::ptr::null(), 0, 0x20006, std::ptr::null(), &mut h, std::ptr::null_mut()) != 0 {
            return false;
        }
        let r = RegSetValueExW(h, w(name).as_ptr(), 0, ty, data.as_ptr(), data.len() as u32);
        RegCloseKey(h);
        r == 0
    }
}
/// REG_SZ; nama kosong = nilai bawaan kunci.
pub fn set(sub: &str, name: &str, val: &str) -> bool {
    let b: Vec<u8> = w(val).iter().flat_map(|c| c.to_le_bytes()).collect();
    set_raw(sub, name, 1, &b)
}
pub fn set_dword(sub: &str, name: &str, val: u32) -> bool {
    set_raw(sub, name, 4, &val.to_le_bytes())
}
pub fn get(sub: &str, name: &str) -> Option<String> {
    unsafe {
        let mut len = 0u32;
        let (k, n) = (w(key(sub)), w(name));
        // 2 = RRF_RT_REG_SZ
        if RegGetValueW(HKCU, k.as_ptr(), n.as_ptr(), 2, std::ptr::null_mut(), std::ptr::null_mut(), &mut len) != 0 {
            return None;
        }
        let mut b = vec![0u16; len as usize / 2 + 1];
        len = (b.len() * 2) as u32;
        if RegGetValueW(HKCU, k.as_ptr(), n.as_ptr(), 2, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut len) != 0 {
            return None;
        }
        let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
        Some(String::from_utf16_lossy(&b[..end]))
    }
}
/// Hapus kunci beserta isinya. Hanya kunci milik aplikasi yang boleh dikirim ke sini.
pub fn delete_tree(sub: &str) -> bool {
    assert!(sub.contains("AllInMarkdown"), "hanya kunci AllInMarkdown");
    unsafe { matches!(RegDeleteTreeW(HKCU, w(key(sub)).as_ptr()), 0 | 2) }
}
pub fn delete_value(sub: &str, name: &str) -> bool {
    unsafe { matches!(RegDeleteKeyValueW(HKCU, w(key(sub)).as_ptr(), w(name).as_ptr()), 0 | 2) }
}

// ---------------- asosiasi berkas

pub const PROG: &str = "AllInMarkdown.Document";
pub const EXTS: [&str; 4] = [".md", ".markdown", ".mdown", ".mkd"];
const CAP: &str = "AllInMarkdown\\Capabilities";
const APP: &str = "Classes\\Applications\\AllInMarkdown.exe";

/// Daftarkan sebagai kandidat aplikasi .md (muncul di "Open with" dan Default apps).
/// Pilihan bawaan yang sudah dibuat pengguna di Windows tidak diubah.
pub fn register(exe: &Path) -> bool {
    let e = exe.display().to_string();
    let cmd = format!("\"{e}\" \"%1\"");
    let c = format!("Classes\\{PROG}");
    let mut ok = set(&c, "", "Markdown document");
    ok &= set(&c, "FriendlyTypeName", "Markdown document");
    // ikon ke-2 di EXE = ikon dokumen
    ok &= set(&format!("{c}\\DefaultIcon"), "", &format!("\"{e}\",1"));
    ok &= set(&format!("{c}\\shell\\open\\command"), "", &cmd);
    ok &= set(APP, "FriendlyAppName", "AllInMarkdown");
    ok &= set(&format!("{APP}\\shell\\open\\command"), "", &cmd);
    ok &= set(CAP, "ApplicationName", "AllInMarkdown");
    ok &= set(CAP, "ApplicationDescription", "Markdown reader and editor by Pandu Studio");
    ok &= set(CAP, "ApplicationIcon", &format!("\"{e}\",0"));
    ok &= set("RegisteredApplications", "AllInMarkdown", &key(CAP));
    for x in EXTS {
        ok &= set(&format!("{CAP}\\FileAssociations"), x, PROG);
        ok &= set(&format!("{APP}\\SupportedTypes"), x, "");
        ok &= set(&format!("Classes\\{x}\\OpenWithProgids"), PROG, "");
    }
    refresh();
    ok
}

pub fn unregister() -> bool {
    let mut ok = delete_tree(&format!("Classes\\{PROG}"));
    ok &= delete_tree(APP);
    ok &= delete_tree("AllInMarkdown");
    ok &= delete_value("RegisteredApplications", "AllInMarkdown");
    for x in EXTS {
        ok &= delete_value(&format!("Classes\\{x}\\OpenWithProgids"), PROG);
    }
    refresh();
    ok
}

/// Program yang terdaftar saat ini, bila ada.
pub fn registered_exe() -> Option<PathBuf> {
    let c = get(&format!("Classes\\{PROG}\\shell\\open\\command"), "")?;
    c.strip_prefix('"')?.split('"').next().map(PathBuf::from)
}

pub fn refresh() {
    if sandbox().is_none() {
        // SHCNE_ASSOCCHANGED
        unsafe { SHChangeNotify(0x0800_0000, 0, std::ptr::null(), std::ptr::null()) }
    }
}

fn assoc(ext: &str, what: u32) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    // 0x400 = ASSOCF_INIT_IGNOREUNKNOWN
    let r = unsafe { AssocQueryStringW(0x400, what, w(ext).as_ptr(), std::ptr::null(), b.as_mut_ptr(), &mut n) };
    if r != 0 {
        return None;
    }
    let end = b.iter().position(|c| *c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&b[..end])).filter(|s| !s.is_empty())
}

/// Aplikasi bawaan Windows untuk ekstensi ini: (program, nama tampilan).
pub fn default_app(ext: &str) -> Option<(PathBuf, String)> {
    let exe = PathBuf::from(assoc(ext, 2)?);
    // "pilih aplikasi" bukan aplikasi bawaan
    if exe.file_name().map(|n| n.eq_ignore_ascii_case("OpenWith.exe")).unwrap_or(true) {
        return None;
    }
    let name = assoc(ext, 4).unwrap_or_else(|| exe.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    Some((exe, name))
}

pub fn same_file(a: &Path, b: &Path) -> bool {
    let k = |p: &Path| std::fs::canonicalize(p).unwrap_or(p.into()).to_string_lossy().to_lowercase();
    k(a) == k(b)
}

pub fn is_default(ext: &str, exe: &Path) -> bool {
    default_app(ext).map(|d| same_file(&d.0, exe)).unwrap_or(false)
}

fn explorer(arg: &str) -> bool {
    std::process::Command::new("explorer").arg(arg).spawn().is_ok()
}
/// Pengaturan Windows > Default apps > AllInMarkdown.
pub fn open_default_apps() -> bool {
    explorer("ms-settings:defaultapps?registeredAppUser=AllInMarkdown")
}
/// Dialog "Open with" Windows untuk ekstensi ini (ada tombol Always).
pub fn open_with(ext: &str) -> bool {
    let f = std::env::temp_dir().join(format!("AllInMarkdown{ext}"));
    if !f.exists() && std::fs::write(&f, "# AllInMarkdown\n").is_err() {
        return false;
    }
    std::process::Command::new("rundll32").arg("shell32.dll,OpenAs_RunDLL").arg(&f).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_roundtrip() {
        // kunci uji terpisah, dihapus di akhir
        std::env::set_var("AIM_SETUP_SANDBOX", std::env::temp_dir());
        let exe = Path::new("C:\\x y\\AllInMarkdown.exe");
        assert!(register(exe));
        assert_eq!(registered_exe().as_deref(), Some(exe));
        assert_eq!(get("RegisteredApplications", "AllInMarkdown").unwrap(), "Software\\AllInMarkdownSetupTest\\AllInMarkdown\\Capabilities");
        assert_eq!(get("Classes\\.md\\OpenWithProgids", PROG).as_deref(), Some(""));
        assert!(unregister());
        assert!(registered_exe().is_none());
        assert!(get("Classes\\.md\\OpenWithProgids", PROG).is_none());
        unsafe {
            RegDeleteTreeW(HKCU, w("Software\\AllInMarkdownSetupTest").as_ptr());
        }
        // ekstensi yang pasti tidak dikenal
        assert!(default_app(".aim-tidak-ada-xyz").is_none());
        assert!(default_app(".txt").is_some() || cfg!(not(windows)));
    }
}
