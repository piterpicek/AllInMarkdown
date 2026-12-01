# AllInMarkdown

A native Markdown reader and editor for Windows, Linux, ChromeOS and macOS, written in Rust with egui. No WebView2, no Electron, 100% offline.

Idea and development: **Pandu Studio** · [Bahasa Indonesia](#bahasa-indonesia)

## Features

- **Live view by default**: read the rendered document, click any block to edit it in place. Type `/` for the insert menu. Source, Split and Read views are one click away.
- **Editor view (WYSIWYG)**: type directly in the rendered document. Clicking never switches to source. Markdown shortcuts (`# `, `- `, `1. `, `> `, `**bold**`), `/` menu, tables with Tab. Only the text you edit is rewritten in the file.
- **Text and code editor**: syntax colours for 30+ languages, multiple cursors (Ctrl+click), column mode (Alt+drag), line operations, case conversion, comments, bookmarks, brace matching, word completion, replace in files.
- **Any language**: Korean, Chinese, Japanese, Thai, Hindi, Cyrillic, Vietnamese and more. Legacy encodings (EUC-KR, GBK, Big5, Shift-JIS, Windows-125x, KOI8...) are detected and kept when saving.
- **Fonts**: choose the reading font and the editor font (Consolas, Courier New as in Notepad++, Cascadia, Lucida Console, ...).
- **Light, classic Windows look**: flat controls, no shadows, no animation, smooth text. Only visible lines are drawn.
- **IDE comforts**: tabs, side panel (files, outline, search, assets) behind a thin strip, find/replace with regex, find in files, command palette, session restore including unsaved documents.
- **GitHub-style rendering**: tables, task lists, alerts, footnotes, `<details>`, front matter, local images and SVG.
- **One `assets` folder**: pasted or dropped images are stored in `assets/` with relative paths and de-duplicated. Checks for broken links and unused assets, renames with reference updates.
- **PDF to Markdown**: headings, paragraphs, lists, tables, code, links. Images come from the PDF source (JPEGs are copied byte for byte).
- **Encodings**: UTF-8, UTF-8 BOM, UTF-16 and 22 legacy encodings; CRLF/LF/CR.
- **Default `.md` app**: *Settings → Default app for .md…* shows which program opens `.md`, registers AllInMarkdown, and opens the Windows page where you choose it (Windows 11 only lets the user choose).

## Install

Download from Releases.

| System | File | How |
| --- | --- | --- |
| Windows 10/11 | `AllInMarkdown-Setup.exe` | Run it |
| Debian, Ubuntu | `allinmarkdown_*_amd64.deb` or `_arm64.deb` | `sudo apt install ./allinmarkdown_*.deb` |
| ChromeOS | the same `.deb` (`amd64` for Intel/AMD, `arm64` for ARM) | Turn on *Settings → Developers → Linux*, then double-click the file in Files |
| Other Linux | `AllInMarkdown-*-linux-*.tar.gz` | Unpack and run `bin/allinmarkdown` (glibc 2.35+) |
| macOS 11+ | `AllInMarkdown-*-macos-universal.dmg` | Drag to Applications. First start: right-click → Open, or *System Settings → Privacy & Security → Open Anyway* (the app is not notarized) |

### Windows

Run `AllInMarkdown-Setup.exe` (see Releases). It installs for the current user only, without administrator rights:

- every file is checked with SHA-256 before and after it is written; a failed install is rolled back;
- it refuses folders that contain other files and never overwrites translations you edited;
- uninstall removes only the files listed in its own manifest. Documents are never touched, and settings are kept unless you ask.

The installer is not code-signed, so Windows SmartScreen may show a warning. Compare the file with `SHA256SUMS.txt`:

```powershell
Get-FileHash AllInMarkdown-Setup.exe
```

Silent: `AllInMarkdown-Setup.exe --silent [--dir X] [--desktop] [--no-start-menu] [--assoc] [--lang id]`

## Shortcuts

| Keys | Action |
| --- | --- |
| Ctrl+F / Ctrl+H / Ctrl+Shift+F | Find / replace / find in files |
| F3, Shift+F3, Ctrl+F3 | Next, previous, find selection |
| Ctrl+D, Ctrl+L | Duplicate line, delete line |
| Ctrl+Shift+Up / Down | Move line |
| Ctrl+J, Ctrl+T | Join lines, swap with previous line |
| Ctrl+U, Ctrl+Shift+U | lowercase, UPPERCASE |
| Ctrl+Q | Toggle comment |
| Ctrl+click, Alt+drag, Alt+Shift+arrows | Add cursor, column selection |
| Ctrl+Shift+D, Ctrl+Alt+D | Select next / all occurrences |
| Ctrl+Space | Complete word |
| Ctrl+F2, F2, Shift+F2 | Bookmark: toggle, next, previous |
| Ctrl+G, Ctrl+M | Go to line, matching brace |
| Ctrl+Alt+1..5 | Source, Split, Live, Read, Editor |

## Languages

Files live in `translate/` next to the program: `en.json` (English, default) and `id.json` (Indonesian). Choose one in *Settings → Language*.

The English text is built into the program, so a missing or broken file never causes an error; a file that exists overrides the built-in text. To add a language, copy `en.json` to `<code>.json`, set `_name`, and translate the values. Keep placeholders such as `{0}`.

## Structure

```text
.
├── crates/
│   ├── core/            # PDF conversion, assets, repository tools, encodings, languages
│   ├── app/             # egui application
│   └── setup/           # per-user installer
├── translate/           # en.json, id.json
├── tools/               # release builds and packages, icons
└── plugins-draft/       # OCR draft for a future plugin, not built
```

## Build

```powershell
cargo build --release
```

Output: `target/release/AllInMarkdown.exe` and `target/release/allinmd-cli.exe`. Ship the `translate` folder next to the program. `tools/build-release.ps1` builds everything, including the installer, into `dist/`.

```powershell
allinmd-cli report.pdf -o docs --pages 1-5
```

## Limits

- Scanned PDFs have no text layer: only their images are extracted (needs an OCR plugin).
- Right-to-left text (Arabic, Hebrew) is readable but not laid out right to left.
- Online images (`http…`) are never loaded.
- Formulas are shown as Unicode approximations; Mermaid is shown as code.

## Adding a converter

Implement the `Converter` trait in `crates/core/src/convert.rs` and register it in `all()`.

---

## Bahasa Indonesia

Pembaca dan editor Markdown native untuk Windows, Linux, ChromeOS, dan macOS, 100% offline. Ide dan pengembangan: **Pandu Studio**.

Tampilan utama adalah **Langsung**: dokumen tampil jadi, klik blok mana pun untuk menyuntingnya. Panel samping dibuka lewat strip tipis di kiri. Bahasa dipilih di *Settings → Language*; berkasnya ada di folder `translate/`. Bila berkas bahasa hilang, aplikasi tetap berjalan dengan bahasa Inggris bawaan. Pasang lewat `AllInMarkdown-Setup.exe` (tanpa administrator); status dan pemasangan aplikasi default `.md` ada di *Pengaturan → Aplikasi default .md…*.

© 2026 Pandu Studio
