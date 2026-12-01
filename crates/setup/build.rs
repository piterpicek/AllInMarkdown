//! Bungkus berkas aplikasi menjadi payload terkompresi dengan SHA-256 tiap berkas.
//! AIM_PAYLOAD_DIR = folder berisi AllInMarkdown.exe, allinmd-cli.exe, translate/.
use sha2::{Digest, Sha256};
use std::{env, fs, io::Write, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=AIM_PAYLOAD_DIR");
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = env::var("AIM_PAYLOAD_DIR").map(PathBuf::from).unwrap_or_else(|_| root.join("../../dist"));
    let mut raw = Vec::new();
    for f in ["AllInMarkdown.exe", "allinmd-cli.exe", "translate/en.json", "translate/id.json"] {
        let p = dir.join(f);
        println!("cargo:rerun-if-changed={}", p.display());
        let Ok(b) = fs::read(&p) else {
            println!("cargo:warning=payload tidak ada: {}", p.display());
            continue;
        };
        raw.extend((f.len() as u16).to_le_bytes());
        raw.extend(f.as_bytes());
        raw.extend((b.len() as u64).to_le_bytes());
        raw.extend(&Sha256::digest(&b)[..]);
        raw.extend(&b);
    }
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&raw).unwrap();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("payload.bin");
    fs::write(out, z.finish().unwrap()).unwrap();

    let mut r = winresource::WindowsResource::new();
    r.set_icon("../app/icon.ico")
        .set("ProductName", "AllInMarkdown")
        .set("FileDescription", "AllInMarkdown Setup")
        .set("CompanyName", "Pandu Studio")
        .set("LegalCopyright", "© 2026 Pandu Studio")
        // asInvoker: tidak pernah meminta hak administrator
        .set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
</assembly>"#,
        );
    if let Err(e) = r.compile() {
        println!("cargo:warning=ikon tidak ditanam: {e}");
    }
}
