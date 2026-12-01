# AllInMarkdown

A native Markdown reader and editor for Windows, written in Rust with egui. No WebView2, no Electron, 100% offline.

Idea and development: **Pandu Studio** · [Bahasa Indonesia](#bahasa-indonesia)

## Features

- **Live view by default**: read the rendered document, click any block to edit it in place. Type `/` for the insert menu. Source, Split and Read views are one click away.
- **Light, classic Windows look**: flat controls, no shadows, no animation, smooth text. Only visible lines are drawn.
- **IDE comforts**: tabs, side panel (files, outline, search, assets) behind a thin strip, find/replace with regex, find in files, command palette, session restore including unsaved documents.
- **GitHub-style rendering**: tables, task lists, alerts, footnotes, `<details>`, front matter, local images and SVG.
- **One `assets` folder**: pasted or dropped images are stored in `assets/` with relative paths and de-duplicated. Checks for broken links and unused assets, renames with reference updates.
- **PDF to Markdown**: headings, paragraphs, lists, tables, code, links. Images come from the PDF source (JPEGs are copied byte for byte).
- **Encodings**: UTF-8, UTF-8 BOM, UTF-16, ANSI; CRLF/LF/CR.
- **Default `.md` app**: *Settings → Set as Markdown app…*

## Languages

Files live in `translate/` next to the program: `en.json` (English, default) and `id.json` (Indonesian). Choose one in *Settings → Language*.

The English text is built into the program, so a missing or broken file never causes an error; a file that exists overrides the built-in text. To add a language, copy `en.json` to `<code>.json`, set `_name`, and translate the values. Keep placeholders such as `{0}`.

## Structure

```text
.
├── crates/
│   ├── core/            # PDF conversion, assets, repository tools, encodings, languages
│   └── app/             # egui application
├── translate/           # en.json, id.json
└── plugins-draft/       # OCR draft for a future plugin, not built
```

## Build

```powershell
cargo build --release
```

Output: `target/release/AllInMarkdown.exe` and `target/release/allinmd-cli.exe`. Ship the `translate` folder next to the program.

```powershell
allinmd-cli report.pdf -o docs --pages 1-5
```

## Limits

- Scanned PDFs have no text layer: only their images are extracted (needs an OCR plugin).
- Online images (`http…`) are never loaded.
- Formulas are shown as Unicode approximations; Mermaid is shown as code.

## Adding a converter

Implement the `Converter` trait in `crates/core/src/convert.rs` and register it in `all()`.

---

## Bahasa Indonesia

Pembaca dan editor Markdown native untuk Windows, 100% offline. Ide dan pengembangan: **Pandu Studio**.

Tampilan utama adalah **Langsung**: dokumen tampil jadi, klik blok mana pun untuk menyuntingnya. Panel samping dibuka lewat strip tipis di kiri. Bahasa dipilih di *Settings → Language*; berkasnya ada di folder `translate/`. Bila berkas bahasa hilang, aplikasi tetap berjalan dengan bahasa Inggris bawaan.

© 2026 Pandu Studio
