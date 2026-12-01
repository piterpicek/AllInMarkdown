fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("icon.ico")
        .set("ProductName", "AllInMarkdown")
        .set("FileDescription", "AllInMarkdown - Markdown reader and editor")
        .set("CompanyName", "Pandu Studio")
        .set("LegalCopyright", "© 2026 Pandu Studio");
    // ikon hanya pemanis: tanpa Windows SDK aplikasi tetap terbangun
    if let Err(e) = r.compile() {
        println!("cargo:warning=ikon tidak ditanam: {e}");
    }
}
