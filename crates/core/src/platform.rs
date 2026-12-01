//! Hal-hal yang berbeda tiap sistem operasi, dengan antarmuka yang sama.
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const EXTS: [&str; 4] = [".md", ".markdown", ".mdown", ".mkd"];

/// Sistem tempat pengguna sendiri yang harus memilih aplikasi bawaan.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Os {
    Windows,
    Mac,
    Linux,
}
pub const OS: Os = if cfg!(windows) {
    Os::Windows
} else if cfg!(target_os = "macos") {
    Os::Mac
} else {
    Os::Linux
};

fn env(k: &str) -> Option<PathBuf> {
    std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from)
}
pub fn home() -> PathBuf {
    env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|| ".".into())
}

/// Folder pengaturan aplikasi.
pub fn data_dir() -> PathBuf {
    match OS {
        Os::Windows => env("APPDATA").unwrap_or_else(|| ".".into()).join("AllInMarkdown"),
        Os::Mac => home().join("Library/Application Support/AllInMarkdown"),
        Os::Linux => env("XDG_CONFIG_HOME").filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(".config")).join("AllInMarkdown"),
    }
}

/// Jalankan dan jangan tinggalkan proses zombi.
fn spawn(c: &mut Command) -> bool {
    match c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut ch) => {
            std::thread::spawn(move || drop(ch.wait()));
            true
        }
        Err(_) => false,
    }
}

/// Buka dengan aplikasi bawaan sistem.
pub fn open(p: &Path) -> bool {
    let cmd = match OS {
        Os::Windows => "explorer",
        Os::Mac => "open",
        Os::Linux => "xdg-open",
    };
    spawn(Command::new(cmd).arg(p))
}

/// Tunjukkan berkas di pengelola berkas.
pub fn reveal(p: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        spawn(Command::new("explorer").raw_arg(format!("/select,\"{}\"", p.display())))
    }
    #[cfg(not(windows))]
    {
        if OS == Os::Mac {
            return spawn(Command::new("open").arg("-R").arg(p));
        }
        // sebagian besar pengelola berkas Linux mendukung antarmuka ini
        let uri = format!("array:string:{}", file_uri(p));
        let ok = Command::new("dbus-send")
            .args(["--session", "--print-reply", "--reply-timeout=1500", "--dest=org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1.ShowItems"])
            .arg(uri)
            .arg("string:")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        ok || open(p.parent().unwrap_or(p))
    }
}

pub fn file_uri(p: &Path) -> String {
    let mut o = String::from("file://");
    for b in p.to_string_lossy().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o += &format!("%{b:02X}"),
        }
    }
    o
}

pub fn same_file(a: &Path, b: &Path) -> bool {
    let k = |p: &Path| {
        let s = std::fs::canonicalize(p).unwrap_or(p.into()).to_string_lossy().into_owned();
        if OS == Os::Linux { s } else { s.to_lowercase() }
    };
    k(a) == k(b)
}

/// Tahun, bulan, hari-dalam-pekan (0 = Minggu), tanggal, jam, menit waktu setempat.
pub fn local_time() -> [u16; 6] {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(t: *mut [u16; 8]);
        }
        let mut t = [0u16; 8];
        unsafe { GetLocalTime(&mut t) };
        [t[0], t[1], t[2], t[3], t[4], t[5]]
    }
    #[cfg(not(windows))]
    {
        // perintah `date` ada di semua sistem POSIX dan memakai zona waktu setempat
        let o = Command::new("date").arg("+%Y %m %w %d %H %M").output().ok();
        let s = o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        let v: Vec<u16> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        v.try_into().unwrap_or([1970, 1, 4, 1, 0, 0])
    }
}

// ---------------- aplikasi bawaan .md

#[cfg(windows)]
pub use crate::win::{default_app, is_default, open_default_apps, open_with, register, registered_exe, unregister};

/// Nama berkas .desktop (Linux).
pub const DESKTOP: &str = "allinmarkdown.desktop";

#[cfg(all(unix, not(target_os = "macos")))]
mod linux {
    use super::*;

    fn apps() -> PathBuf {
        env("XDG_DATA_HOME").filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(".local/share")).join("applications")
    }
    /// Kutip jalur untuk baris Exec (spesifikasi Desktop Entry).
    pub fn exec_quote(p: &Path) -> String {
        let mut o = String::from("\"");
        for c in p.to_string_lossy().chars() {
            match c {
                '"' | '`' | '$' | '\\' => {
                    o.push_str("\\\\");
                    o.push(c);
                }
                '%' => o.push_str("%%"),
                c => o.push(c),
            }
        }
        o + "\""
    }
    pub fn desktop_entry(exe: &Path) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nName=AllInMarkdown\nGenericName=Markdown Editor\nComment=Markdown reader and editor by Pandu Studio\nComment[id]=Pembaca dan editor Markdown dari Pandu Studio\nExec={} %F\nIcon=allinmarkdown\nTerminal=false\nCategories=Office;TextEditor;Utility;\nMimeType=text/markdown;text/x-markdown;\nStartupWMClass=allinmarkdown\n",
            exec_quote(exe)
        )
    }
    fn query() -> Option<String> {
        let o = Command::new("xdg-mime").args(["query", "default", "text/markdown"]).stderr(Stdio::null()).output().ok()?;
        Some(String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty())
    }
    /// Paket .deb sudah memasang entri sistem.
    fn system_entry() -> bool {
        Path::new("/usr/share/applications").join(DESKTOP).is_file()
    }
    pub fn register(exe: &Path) -> bool {
        if !system_entry() {
            let d = apps();
            if std::fs::create_dir_all(&d).is_err() || std::fs::write(d.join(DESKTOP), desktop_entry(exe)).is_err() {
                return false;
            }
            let _ = Command::new("update-desktop-database").arg(&d).stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
        let mut c = Command::new("xdg-mime");
        c.args(["default", DESKTOP, "text/markdown", "text/x-markdown"]).stderr(Stdio::null());
        c.status().map(|s| s.success()).unwrap_or(false)
    }
    pub fn unregister() -> bool {
        // hanya entri milik pengguna; entri paket sistem tidak disentuh
        let p = apps().join(DESKTOP);
        !p.exists() || std::fs::remove_file(p).is_ok()
    }
    pub fn registered_exe() -> Option<PathBuf> {
        (system_entry() || apps().join(DESKTOP).is_file()).then(|| std::env::current_exe().ok()).flatten()
    }
    pub fn default_app(_ext: &str) -> Option<(PathBuf, String)> {
        let q = query()?;
        if q == DESKTOP {
            return Some((std::env::current_exe().ok()?, "AllInMarkdown".into()));
        }
        let n = q.trim_end_matches(".desktop").to_string();
        Some((PathBuf::from(&q), n))
    }
    pub fn is_default(_ext: &str, _exe: &Path) -> bool {
        query().as_deref() == Some(DESKTOP)
    }
    pub fn open_default_apps() -> bool {
        false
    }
    pub fn open_with(_ext: &str) -> bool {
        false
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn entry() {
            let e = desktop_entry(Path::new("/opt/a b/x$y"));
            assert!(e.contains("Exec=\"/opt/a b/x\\\\$y\" %F\n"), "{e}");
            assert!(e.contains("MimeType=text/markdown;"));
        }
    }
}
#[cfg(all(unix, not(target_os = "macos")))]
pub use linux::*;

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    /// Bundel .app yang memuat program ini.
    pub fn bundle() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        exe.ancestors().find(|p| p.extension().map(|e| e == "app").unwrap_or(false)).map(|p| p.to_path_buf())
    }
    pub fn register(_exe: &Path) -> bool {
        // LaunchServices membaca jenis berkas dari Info.plist di dalam bundel
        let tool = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
        match bundle() {
            Some(b) => Command::new(tool).arg("-f").arg(b).status().map(|s| s.success()).unwrap_or(false),
            None => false,
        }
    }
    pub fn unregister() -> bool {
        true
    }
    pub fn registered_exe() -> Option<PathBuf> {
        bundle().and_then(|_| std::env::current_exe().ok())
    }
    pub fn default_app(_ext: &str) -> Option<(PathBuf, String)> {
        None
    }
    pub fn is_default(_ext: &str, _exe: &Path) -> bool {
        // macOS tidak punya cara baca yang sederhana; jangan bertanya terus
        true
    }
    pub fn open_default_apps() -> bool {
        false
    }
    /// Tunjukkan contoh .md di Finder: Get Info > Open with > Change All.
    pub fn open_with(ext: &str) -> bool {
        let f = std::env::temp_dir().join(format!("AllInMarkdown{ext}"));
        (f.exists() || std::fs::write(&f, "# AllInMarkdown\n").is_ok()) && super::reveal(&f)
    }
}
#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basics() {
        assert!(data_dir().ends_with("AllInMarkdown"));
        let t = local_time();
        assert!(t[0] >= 2024 && (1..=12).contains(&t[1]) && t[2] < 7 && t[4] < 24, "{t:?}");
        assert_eq!(file_uri(Path::new("/a b/é.md")), "file:///a%20b/%C3%A9.md");
    }
}
