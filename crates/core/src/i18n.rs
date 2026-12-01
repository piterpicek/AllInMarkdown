//! Interface language. The English text in the source code is the key and the built-in
//! default; `translate/<code>.json` overrides it when present. A missing or broken file
//! never fails: every string simply falls back to English.
use std::{
    collections::HashMap,
    fmt::Display,
    path::{Path, PathBuf},
    sync::{OnceLock, RwLock},
};

type Map = HashMap<String, &'static str>;
fn table() -> &'static RwLock<Map> {
    static T: OnceLock<RwLock<Map>> = OnceLock::new();
    T.get_or_init(Default::default)
}

/// Translate a key (English text).
pub fn tr(key: &'static str) -> &'static str {
    table().read().ok().and_then(|t| t.get(key).copied()).unwrap_or(key)
}

/// Translate and fill `{0}`, `{1}`, ...
pub fn trf(key: &'static str, args: &[&dyn Display]) -> String {
    let mut s = tr(key).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), &a.to_string());
    }
    s
}

/// Folders searched, weakest first: beside the program, then the user data folder.
pub fn dirs(data: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        // the first ancestors cover `dist/` and `target/<profile>/` while developing
        if let Some(d) = exe.ancestors().skip(1).take(4).map(|a| a.join("translate")).find(|d| d.is_dir()) {
            v.push(d);
        }
        // Linux: /usr/bin -> /usr/share; macOS: Contents/MacOS -> Contents/Resources
        if let Some(b) = exe.parent().and_then(|p| p.parent()) {
            v.extend([b.join("share/allinmarkdown/translate"), b.join("Resources/translate")].into_iter().filter(|d| d.is_dir()));
        }
    }
    v.push(data.join("translate"));
    v
}

fn read(p: &Path) -> Option<HashMap<String, String>> {
    parse(&std::fs::read(p).ok()?)
}

fn parse(b: &[u8]) -> Option<HashMap<String, String>> {
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b);
    let v: serde_json::Value = serde_json::from_slice(b).ok()?;
    Some(v.as_object()?.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect())
}

/// Available languages as (code, display name). English is always listed.
pub fn list(dirs: &[PathBuf]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = vec![("en".into(), "English".into())];
    for d in dirs {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().map(|x| x.eq_ignore_ascii_case("json")) != Some(true) {
                continue;
            }
            let code = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            let Some(m) = read(&p) else { continue };
            let name = m.get("_name").cloned().unwrap_or_else(|| code.clone());
            match v.iter_mut().find(|x| x.0 == code) {
                Some(x) => x.1 = name,
                None => v.push((code, name)),
            }
        }
    }
    v[1..].sort();
    v
}

/// Load from memory (used by the installer).
pub fn load_bytes(b: &[u8]) -> bool {
    let Some(x) = parse(b) else { return false };
    let m: Map = x.into_iter().filter(|(k, v)| !v.is_empty() && !k.starts_with('_')).map(|(k, v)| (k, &*Box::leak(v.into_boxed_str()))).collect();
    if let Ok(mut t) = table().write() {
        *t = m;
    }
    true
}

/// Load a language. Returns false when no usable file was found (English is used).
pub fn load(dirs: &[PathBuf], code: &str) -> bool {
    let mut m: Map = HashMap::new();
    let mut found = false;
    // the code comes from settings: never let it leave the folder
    if !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        for d in dirs {
            if let Some(x) = read(&d.join(format!("{code}.json"))) {
                found = true;
                for (k, v) in x {
                    if !v.is_empty() && !k.starts_with('_') {
                        m.insert(k, Box::leak(v.into_boxed_str()));
                    }
                }
            }
        }
    }
    if let Ok(mut t) = table().write() {
        *t = m;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_and_override() {
        let d = std::env::temp_dir().join(format!("aim-i18n-{}", std::process::id()));
        let ds = vec![d.clone()];
        assert!(!load(&ds, "xx"));
        assert_eq!(tr("Open"), "Open");
        assert_eq!(list(&ds).len(), 1);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("xx.json"), "{\"_name\":\"Uji\",\"Open\":\"Buka\",\"{0} of {1}\":\"{1}/{0}\",\"Kosong\":\"\"}").unwrap();
        std::fs::write(d.join("rusak.json"), "{ bukan json").unwrap();
        assert!(load(&ds, "xx"));
        assert_eq!(tr("Open"), "Buka");
        assert_eq!(trf("{0} of {1}", &[&1, &2]), "2/1");
        assert_eq!(tr("Kosong"), "Kosong");
        assert_eq!(tr("Missing"), "Missing");
        assert_eq!(list(&ds), [("en".into(), "English".into()), ("xx".into(), "Uji".to_string())]);
        assert!(!load(&ds, "rusak"));
        assert!(!load(&ds, "../xx"));
        assert_eq!(tr("Open"), "Open");
        std::fs::remove_dir_all(&d).unwrap();
    }
    /// Placeholders in every shipped translation must match its key.
    #[test]
    fn shipped_files() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../translate");
        for f in ["en.json", "id.json"] {
            let m = read(&d.join(f)).expect(f);
            assert!(m.contains_key("_name"));
            for (k, v) in m {
                for i in 0..6 {
                    let p = format!("{{{i}}}");
                    assert_eq!(k.contains(&p), v.contains(&p), "{f}: {k}");
                }
            }
        }
    }
}
