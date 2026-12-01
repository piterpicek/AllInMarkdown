fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-changed=doc.ico");
    // sumber daya Windows hanya untuk target Windows
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    // ikon pertama = EXE dan shortcut, kedua = dokumen .md
    r.set_icon_with_id("icon.ico", "1")
        .set_icon_with_id("doc.ico", "2")
        .set("ProductName", "AllInMarkdown")
        .set("FileDescription", "AllInMarkdown - Markdown reader and editor")
        .set("CompanyName", "Pandu Studio")
        .set("LegalCopyright", "© 2026 Pandu Studio");
    // ikon hanya pemanis: tanpa Windows SDK aplikasi tetap terbangun
    if let Err(e) = r.compile() {
        println!("cargo:warning=ikon tidak ditanam: {e}");
    }
}
