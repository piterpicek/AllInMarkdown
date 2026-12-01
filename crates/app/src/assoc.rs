//! Pendaftaran AllInMarkdown sebagai aplikasi .md (hanya pengguna ini, atas permintaan).
use std::{os::windows::process::CommandExt, process::Command};

const PROG: &str = "AllInMarkdown.Document";
const EXTS: [&str; 2] = [".md", ".markdown"];

fn reg(args: &[&str]) -> bool {
    // 0x08000000 = CREATE_NO_WINDOW
    Command::new("reg").args(args).creation_flags(0x0800_0000).output().map(|o| o.status.success()).unwrap_or(false)
}
fn set(key: &str, name: Option<&str>, val: &str) -> bool {
    let k = format!("HKCU\\Software\\{key}");
    match name {
        Some(n) => reg(&["add", &k, "/v", n, "/d", val, "/f"]),
        None => reg(&["add", &k, "/ve", "/d", val, "/f"]),
    }
}

pub fn register() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = exe.display().to_string();
    let c = format!("Classes\\{PROG}");
    let cap = "AllInMarkdown\\Capabilities";
    let mut ok = set(&c, None, "Markdown document")
        && set(&format!("{c}\\DefaultIcon"), None, &format!("{exe},0"))
        && set(&format!("{c}\\shell\\open\\command"), None, &format!("\"{exe}\" \"%1\""))
        && set(cap, Some("ApplicationName"), "AllInMarkdown")
        && set(cap, Some("ApplicationDescription"), "Markdown reader and editor by Pandu Studio")
        && set("RegisteredApplications", Some("AllInMarkdown"), "Software\\AllInMarkdown\\Capabilities");
    for e in EXTS {
        ok &= set(&format!("{cap}\\FileAssociations"), Some(e), PROG);
        ok &= set(&format!("Classes\\{e}\\OpenWithProgids"), Some(PROG), "");
    }
    if ok {
        // Windows mewajibkan pengguna sendiri yang mengesahkan aplikasi bawaan
        let _ = Command::new("explorer").arg("ms-settings:defaultapps?registeredAppUser=AllInMarkdown").spawn();
    }
    ok
}

pub fn unregister() -> bool {
    let mut ok = reg(&["delete", &format!("HKCU\\Software\\Classes\\{PROG}"), "/f"]);
    ok &= reg(&["delete", "HKCU\\Software\\AllInMarkdown", "/f"]);
    ok &= reg(&["delete", "HKCU\\Software\\RegisteredApplications", "/v", "AllInMarkdown", "/f"]);
    for e in EXTS {
        ok &= reg(&["delete", &format!("HKCU\\Software\\Classes\\{e}\\OpenWithProgids"), "/v", PROG, "/f"]);
    }
    ok
}

pub fn registered() -> bool {
    reg(&["query", &format!("HKCU\\Software\\Classes\\{PROG}\\shell\\open\\command")])
}
