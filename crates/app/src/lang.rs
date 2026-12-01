//! Bahasa pemrograman yang dikenali untuk sorotan dan komentar.
pub struct Lang {
    pub id: &'static str,
    pub name: &'static str,
    pub exts: &'static [&'static str],
    pub line: &'static str,
    pub block: Option<(&'static str, &'static str)>,
}

const C: Option<(&str, &str)> = Some(("/*", "*/"));
const X: Option<(&str, &str)> = Some(("<!--", "-->"));

macro_rules! langs {
    ($($id:literal $name:literal $exts:expr, $line:literal, $block:expr;)*) => {
        pub static LANGS: &[Lang] = &[$(Lang { id: $id, name: $name, exts: &$exts, line: $line, block: $block }),*];
    };
}
langs! {
    "md" "Markdown" ["md", "markdown", "mdown", "mkd"], "", X;
    "text" "Plain text" ["txt", "log", "text"], "", None;
    "bash" "Bash" ["sh", "bash", "zsh"], "#", None;
    "batch" "Batch" ["bat", "cmd"], "REM ", None;
    "c" "C" ["c", "h"], "//", C;
    "cpp" "C++" ["cpp", "cc", "cxx", "hpp", "hh", "ino"], "//", C;
    "csharp" "C#" ["cs"], "//", C;
    "css" "CSS" ["css", "scss", "less"], "", C;
    "dart" "Dart" ["dart"], "//", C;
    "diff" "Diff" ["diff", "patch"], "", None;
    "dockerfile" "Dockerfile" ["dockerfile"], "#", None;
    "go" "Go" ["go"], "//", C;
    "html" "HTML" ["html", "htm", "xhtml", "vue"], "", X;
    "ini" "INI" ["ini", "cfg", "conf", "properties", "env"], ";", None;
    "java" "Java" ["java"], "//", C;
    "javascript" "JavaScript" ["js", "mjs", "cjs", "jsx"], "//", C;
    "json" "JSON" ["json", "jsonc"], "//", C;
    "kotlin" "Kotlin" ["kt", "kts"], "//", C;
    "lua" "Lua" ["lua"], "--", Some(("--[[", "]]"));
    "makefile" "Makefile" ["mk", "makefile"], "#", None;
    "perl" "Perl" ["pl", "pm"], "#", None;
    "php" "PHP" ["php"], "//", C;
    "powershell" "PowerShell" ["ps1", "psm1", "psd1"], "#", Some(("<#", "#>"));
    "python" "Python" ["py", "pyw"], "#", None;
    "r" "R" ["r"], "#", None;
    "ruby" "Ruby" ["rb"], "#", None;
    "rust" "Rust" ["rs"], "//", C;
    "shader" "Shader (HLSL/GLSL)" ["shader", "hlsl", "glsl", "cg", "fx", "frag", "vert"], "//", C;
    "sql" "SQL" ["sql"], "--", C;
    "swift" "Swift" ["swift"], "//", C;
    "toml" "TOML" ["toml"], "#", None;
    "typescript" "TypeScript" ["ts", "tsx"], "//", C;
    "xml" "XML" ["xml", "svg", "xaml", "csproj", "props", "manifest", "plist"], "", X;
    "yaml" "YAML" ["yml", "yaml"], "#", None;
}

pub fn by_id(id: &str) -> Option<&'static Lang> {
    LANGS.iter().find(|l| l.id == id)
}
pub fn by_path(p: &std::path::Path) -> Option<&'static Lang> {
    let name = p.file_name()?.to_string_lossy().to_lowercase();
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| name.clone());
    LANGS.iter().find(|l| l.exts.contains(&ext.as_str()))
}

/// Keadaan komentar blok di awal tiap baris (0 = kode, 5 = di dalam komentar).
pub fn states(lines: &[String], l: &Lang) -> Vec<u8> {
    let Some((a, z)) = l.block.filter(|_| l.id != "md") else { return vec![0; lines.len()] };
    let mut v = Vec::with_capacity(lines.len());
    let mut inside = false;
    for s in lines {
        v.push(if inside { 5 } else { 0 });
        let mut i = 0;
        loop {
            if inside {
                match s[i..].find(z) {
                    Some(k) => {
                        inside = false;
                        i += k + z.len();
                    }
                    None => break,
                }
            } else {
                let Some(k) = s[i..].find(a) else { break };
                // komentar baris atau string mendahului: bukan pembuka
                let pre = &s[i..i + k];
                if !l.line.is_empty() && pre.contains(l.line) || pre.matches('"').count() % 2 == 1 {
                    break;
                }
                inside = true;
                i += k + a.len();
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detect_and_states() {
        assert_eq!(by_path("a/B.RS".as_ref()).unwrap().id, "rust");
        assert_eq!(by_path("Dockerfile".as_ref()).unwrap().id, "dockerfile");
        assert!(by_path("x.tidakada".as_ref()).is_none());
        let l: Vec<String> = ["a /* b", "c", "d */ e /* f */ g", "\"/*\" h", "// /* i", "j"].iter().map(|s| s.to_string()).collect();
        assert_eq!(states(&l, by_id("rust").unwrap()), [0, 5, 5, 0, 0, 0]);
    }
}
