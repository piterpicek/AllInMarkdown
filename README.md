<div align="center">

<img src="crates/app/icon256.png" width="112" alt="AllInMarkdown">

# AllInMarkdown

**One small native app to read, write and convert Markdown.**

Windows · Linux · ChromeOS · macOS

No browser engine. No account. No internet. Just your files.

[Download](../../releases/latest) · [Features](#see-it-in-action) · [Shortcuts](#shortcuts) · [Build](#build) · [Bahasa Indonesia](README.id.md)

</div>

![Live view with the file panel open](assets/live.png)

## Why AllInMarkdown?

| | |
| --- | --- |
| **Light** | A native Rust program of about 12 MB. No Electron, no WebView2. Only the visible lines are drawn. |
| **100% offline** | It never connects to the internet. Online images are never loaded. |
| **What you see is the document** | Read the rendered page and edit it right there. The Markdown source is one click away. |
| **Your files stay yours** | Plain `.md` files and one `assets` folder. Only the text you edit is rewritten. |
| **More than Markdown** | A text and code editor with the Notepad++ shortcuts you already know. |
| **PDF to Markdown** | Headings, lists, tables and the original images, extracted on your computer. |

## See it in action

### Write in the finished document

The **Editor** view is WYSIWYG: click and type, and the source never appears. Use `# `, `- `, `> ` or `**bold**`, press `/` for the insert menu, and Tab through table cells.

![Editor view](assets/editor.png)

Five views are one click away: **Editor**, **Live** (click a block to edit it), **Split**, **Source** and **Read**.

### Source and result, side by side

![Split view](assets/split.png)

### Turn a PDF into Markdown

Right-click a PDF, or drop it on the window. Text becomes headings, paragraphs, lists and tables; images are taken from the PDF itself and saved in `assets`.

| Choose the options | Get a Markdown document |
| --- | --- |
| ![PDF conversion options](assets/pdf.png) | ![Converted document](assets/pdf-result.png) |

### A code editor too

Syntax colours for 30+ languages, line numbers, multiple cursors, column selection, line operations, bookmarks, brace matching, word completion, and find/replace with regular expressions in one file or a whole folder.

![Find and replace in a Rust file](assets/code.png)

### Every language, no question marks

Korean, Chinese, Japanese, Portuguese, Thai, Hindi, Cyrillic, Vietnamese and more. UTF-8, UTF-16 and 22 legacy encodings (EUC-KR, GBK, Big5, Shift-JIS, Windows-125x, KOI8…) are detected and kept when you save.

![Text in eleven languages](assets/languages.png)

### Dark theme and command palette

| Dark theme | Command palette (Ctrl+Shift+P) |
| --- | --- |
| ![Dark theme](assets/dark.png) | ![Command palette](assets/palette.png) |

<details>
<summary><b>All features</b></summary>

- **GitHub-style rendering**: tables, task lists, alerts, footnotes, `<details>`, front matter, local images and SVG.
- **One `assets` folder**: pasted or dropped images are stored with relative paths and de-duplicated. Finds broken links and unused assets, and updates references when you rename.
- **Workspace**: tabs, side panel (files, outline, search, assets) behind a thin strip, repository view, session restore including unsaved documents.
- **Editing**: duplicate, move, join, sort and de-duplicate lines, case conversion, comments, trim spaces, indent guides, read-only mode.
- **Fonts**: choose the reading font and the editor font (Consolas, Courier New as in Notepad++, Cascadia, Lucida Console…).
- **Classic flat look**: no shadows, no animation, smooth text.
- **Interface languages**: English and Indonesian, and you can add your own.
- **Default `.md` app**: *Settings → Default app for .md…* shows which program opens `.md` and helps you change it.

</details>

## Install

Get the file for your system from [Releases](../../releases/latest).

| System | File | How |
| --- | --- | --- |
| Windows 10/11 | `AllInMarkdown-Setup.exe` | Run it. No administrator rights needed. |
| Debian, Ubuntu | `allinmarkdown_*_amd64.deb` or `_arm64.deb` | `sudo apt install ./allinmarkdown_*.deb` |
| ChromeOS | The same `.deb` (`amd64` for Intel/AMD, `arm64` for ARM) | Turn on *Settings → Developers → Linux*, then double-click the file in Files. |
| Other Linux | `AllInMarkdown-*-linux-*.tar.gz` | Unpack and run `bin/allinmarkdown` (glibc 2.35+). |
| macOS 11+ | `AllInMarkdown-*-macos-universal.dmg` | Drag to Applications. First start: right-click → Open, or *System Settings → Privacy & Security → Open Anyway*. |

> [!NOTE]
> The files are not signed with a paid certificate, so Windows SmartScreen or macOS Gatekeeper may show a warning. Compare your download with `SHA256SUMS.txt` in the release.

<details>
<summary><b>How the Windows installer keeps you safe</b></summary>

- Every file is checked with SHA-256 before and after it is written; a failed install is rolled back.
- It refuses folders that contain other files and never overwrites translations you edited.
- Uninstall removes only the files listed in its own manifest. Documents are never touched, and settings are kept unless you ask.

```powershell
Get-FileHash AllInMarkdown-Setup.exe
```

Silent: `AllInMarkdown-Setup.exe --silent [--dir X] [--desktop] [--no-start-menu] [--assoc] [--lang id]`

</details>

## Shortcuts

| Keys | Action |
| --- | --- |
| Ctrl+Shift+P | Command palette |
| Ctrl+Alt+1..5 | Source, Split, Live, Read, Editor |
| Ctrl+F / Ctrl+H / Ctrl+Shift+F | Find / replace / find in files |
| Ctrl+D, Ctrl+L | Duplicate line, delete line |
| Ctrl+Shift+Up / Down | Move line |
| Ctrl+Q | Toggle comment |
| Ctrl+click, Alt+drag, Alt+Shift+arrows | Add cursor, column selection |
| Ctrl+Shift+D, Ctrl+Alt+D | Select next / all occurrences |

<details>
<summary><b>More shortcuts</b></summary>

| Keys | Action |
| --- | --- |
| F3, Shift+F3, Ctrl+F3 | Next, previous, find selection |
| Ctrl+J, Ctrl+T | Join lines, swap with previous line |
| Ctrl+U, Ctrl+Shift+U | lowercase, UPPERCASE |
| Ctrl+Space | Complete word |
| Ctrl+F2, F2, Shift+F2 | Bookmark: toggle, next, previous |
| Ctrl+G, Ctrl+M | Go to line, matching brace |
| Ctrl+B, Ctrl+I, Ctrl+E, Ctrl+K | Bold, italic, code, link |
| Ctrl+Shift+M | Convert PDF to Markdown |

</details>

## Add your language

Copy `translate/en.json` to `translate/<code>.json`, set `_name`, and translate the values. Keep placeholders such as `{0}`, then choose it in *Settings → Language*. English is built into the program, so a missing or broken file never causes an error.

## Build

```sh
cargo build --release
```

This builds the app and `allinmd-cli`, the command-line converter:

```sh
allinmd-cli report.pdf -o docs --pages 1-5
```

Ship the `translate` folder next to the program. `tools/build-release.ps1` makes the Windows installer; `tools/package-linux.sh` and `tools/package-macos.sh` make the other packages.

```text
.
├── crates/
│   ├── core/            # PDF conversion, assets, encodings, languages
│   ├── app/             # egui application
│   └── setup/           # Windows installer
├── assets/              # screenshots
├── translate/           # en.json, id.json
├── tools/               # release builds, packages, icons
└── plugins-draft/       # OCR draft for a future plugin, not built
```

To add a converter, implement the `Converter` trait in `crates/core/src/convert.rs` and register it in `all()`.

## Known limits

- Scanned PDFs have no text layer: only their images are extracted.
- Right-to-left text (Arabic, Hebrew) is readable but not laid out right to left.
- Formulas are shown as Unicode approximations; Mermaid is shown as code.
- The Editor view opens documents up to 2 MB; larger files use the other views.

---

<div align="center">

Idea and development: **Pandu Studio** · © 2026

</div>
