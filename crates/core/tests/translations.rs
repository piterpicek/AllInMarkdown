//! Semua teks antarmuka harus ada di translate/en.json dan translate/id.json.
use std::{collections::BTreeSet, fs, path::Path};

fn keys(src: &str, out: &mut BTreeSet<String>) {
    let re = regex::Regex::new(r#"\btrf?\(\s*"((?:[^"\\]|\\.)*)""#).unwrap();
    let un = |s: &str| serde_json::from_str::<String>(&format!("\"{}\"", s.replace("\\'", "'"))).unwrap();
    for c in re.captures_iter(src) {
        out.insert(un(&c[1]));
    }
    // daftar perintah dan nama tampilan diterjemahkan saat ditampilkan
    let cmd = regex::Regex::new(r#"(?m)^\s*\([A-Z]\w*(?:\([^)]*\))?, "([^"]+)", "#).unwrap();
    for c in cmd.captures_iter(src) {
        out.insert(un(&c[1]));
    }
    for c in regex::Regex::new(r#"\(Mode::\w+, "(\w+)"\)"#).unwrap().captures_iter(src) {
        out.insert(c[1].to_string());
    }
}

#[test]
fn every_key_is_translated() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut k = BTreeSet::new();
    for d in ["crates/app/src", "crates/core/src", "crates/core/src/pdf", "crates/setup/src"] {
        for e in fs::read_dir(root.join(d)).unwrap().flatten() {
            let p = e.path();
            if p.extension().map(|x| x == "rs").unwrap_or(false) && !p.ends_with("i18n.rs") {
                let s = fs::read_to_string(&p).unwrap();
                keys(s.split("mod tests {").next().unwrap(), &mut k);
            }
        }
    }
    assert!(k.len() > 200, "{}", k.len());
    for f in ["en.json", "id.json"] {
        let v: serde_json::Value = serde_json::from_slice(&fs::read(root.join("translate").join(f)).unwrap()).unwrap();
        let missing: Vec<_> = k.iter().filter(|x| v.get(x.as_str()).is_none()).collect();
        assert!(missing.is_empty(), "{f}: {missing:#?}");
    }
}
