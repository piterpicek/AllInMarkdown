//! Struktur proyek ala GitHub, sepenuhnya lokal (tanpa jaringan, tanpa git).
use crate::i18n::{tr, trf};
use std::{collections::HashMap, fs, io, path::{Path, PathBuf}};

/// Buat kerangka; berkas yang sudah ada tidak pernah ditimpa.
pub fn scaffold(root: &Path, name: &str) -> io::Result<Vec<PathBuf>> {
    let mut made = Vec::new();
    let mut put = |rel: &str, body: String| -> io::Result<()> {
        let p = root.join(rel);
        if p.exists() {
            return Ok(());
        }
        if let Some(d) = p.parent() {
            fs::create_dir_all(d)?;
        }
        fs::write(&p, body)?;
        made.push(p);
        Ok(())
    };
    put(
        "README.md",
        trf(
            "# {0}\n\nShort project description.\n\n## Contents\n\n- [Documentation](docs/README.md)\n\n## Structure\n\n```text\n.\n├── README.md\n├── docs/      # Markdown documents\n└── assets/    # all images\n```\n",
            &[&name],
        ),
    )?;
    put("docs/README.md", tr("# Documentation\n\nImages live in the `assets/` folder and are referenced with relative paths, for example `../assets/name.png`.\n").into())?;
    put("assets/.gitkeep", String::new())?;
    put(".gitignore", "# System\nThumbs.db\nDesktop.ini\n.DS_Store\n\n# Temporary\n*.aim-tmp\n*.bak\n~$*\n".into())?;
    put(".gitattributes", "* text=auto\n*.md text eol=lf\n*.png binary\n*.jpg binary\n*.jpeg binary\n*.gif binary\n*.webp binary\n*.pdf binary\n".into())?;
    Ok(made)
}

/// Anchor judul seperti GitHub: huruf kecil, buang tanda baca, spasi menjadi '-'.
pub fn heading_slug(t: &str) -> String {
    let mut o = String::new();
    for c in t.trim().chars() {
        if c.is_alphanumeric() || c == '_' || c == '-' {
            o.extend(c.to_lowercase());
        } else if c == ' ' {
            o.push('-');
        }
    }
    o
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub slug: String,
    pub line: usize,
}

pub fn headings(text: &str) -> Vec<Heading> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let mut v: Vec<Heading> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut cur: Option<(u8, usize, String)> = None;
    let (mut line, mut last) = (0usize, 0usize);
    for (e, r) in Parser::new_ext(text, Options::ENABLE_GFM | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS).into_offset_iter() {
        match e {
            Event::Start(Tag::Heading { level, .. }) => {
                if r.start > last {
                    line += text.as_bytes()[last..r.start].iter().filter(|b| **b == b'\n').count();
                    last = r.start;
                }
                cur = Some((level as u8, line, String::new()));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, line, text)) = cur.take() {
                    let base = heading_slug(&text);
                    let n = seen.entry(base.clone()).or_insert(0);
                    let slug = if *n == 0 { base.clone() } else { format!("{base}-{n}") };
                    *n += 1;
                    v.push(Heading { level, text, slug, line });
                }
            }
            Event::Text(t) | Event::Code(t) => {
                if let Some(c) = &mut cur {
                    c.2.push_str(&t);
                }
            }
            _ => {}
        }
    }
    v
}

pub fn toc(text: &str) -> String {
    let hs: Vec<Heading> = headings(text);
    // judul H1 tunggal dianggap judul dokumen
    let skip1 = hs.iter().filter(|h| h.level == 1).count() == 1;
    let list: Vec<&Heading> = hs.iter().filter(|h| !(skip1 && h.level == 1)).collect();
    let min = list.iter().map(|h| h.level).min().unwrap_or(1);
    list.iter().map(|h| format!("{}- [{}](#{})\n", "  ".repeat((h.level - min) as usize), h.text.replace(['[', ']'], ""), h.slug)).collect()
}

const TOC_A: &str = "<!-- toc -->";
const TOC_B: &str = "<!-- /toc -->";

/// Perbarui blok daftar isi yang ada, atau None bila dokumen belum punya blok.
pub fn update_toc(text: &str) -> Option<String> {
    let a = text.find(TOC_A)?;
    let b = text[a..].find(TOC_B)? + a;
    let body = toc(text);
    Some(format!("{}{TOC_A}\n\n{body}\n{}", &text[..a], &text[b..]))
}
pub fn toc_block(text: &str) -> String {
    format!("{TOC_A}\n\n{}\n{TOC_B}\n", toc(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slugs_and_toc() {
        let t = "# Judul\n\n## Apa itu `kode`?\n\nx\n\n## Sama\n\n### Sub & Anak\n\n## Sama\n";
        let h = headings(t);
        assert_eq!(h.iter().map(|x| x.slug.as_str()).collect::<Vec<_>>(), ["judul", "apa-itu-kode", "sama", "sub--anak", "sama-1"]);
        assert_eq!(h[2].line, 6);
        assert!(toc(t).contains("  - [Sub & Anak](#sub--anak)\n"));
        let w = format!("{}\n{t}", toc_block(t));
        assert_eq!(update_toc(&w).unwrap(), w);
    }
}
