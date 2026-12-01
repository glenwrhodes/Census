//! Language table and detection by file name or extension.

use std::path::Path;

/// A string literal delimiter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quote {
    pub open: &'static str,
    pub close: &'static str,
    /// A backslash escapes the next character inside the string.
    pub escapes: bool,
    /// The string may continue onto the next line.
    pub multiline: bool,
}

const fn q(open: &'static str, close: &'static str, escapes: bool, multiline: bool) -> Quote {
    Quote { open, close, escapes, multiline }
}

const DQ: Quote = q("\"", "\"", true, false);
const DQ_MULTI: Quote = q("\"", "\"", true, true);
const DQ_RAW: Quote = q("\"", "\"", false, false);
const SQ: Quote = q("'", "'", true, false);
const SQ_RAW: Quote = q("'", "'", false, false);
const BACKTICK: Quote = q("`", "`", true, true);
const BACKTICK_RAW: Quote = q("`", "`", false, true);
const TRIPLE_DQ: Quote = q("\"\"\"", "\"\"\"", true, true);
const TRIPLE_SQ: Quote = q("'''", "'''", true, true);

const C_BLOCK: &[(&str, &str)] = &[("/*", "*/")];
const HTML_BLOCK: &[(&str, &str)] = &[("<!--", "-->")];

/// How to read one language: which files it covers and its comment and string syntax.
#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    pub name: &'static str,
    /// Lower-case extensions without the dot.
    pub extensions: &'static [&'static str],
    /// Exact file names (compared without regard to case).
    pub filenames: &'static [&'static str],
    pub line_comments: &'static [&'static str],
    pub block_comments: &'static [(&'static str, &'static str)],
    /// Block comments nest (`/* /* */ */` is one comment).
    pub nested_comments: bool,
    /// Longer delimiters must come first (`"""` before `"`).
    pub quotes: &'static [Quote],
    /// `'x'` is a character literal, but a lone `'` (a Rust lifetime) is plain code.
    pub char_literals: bool,
}

const BASE: Language = Language {
    name: "",
    extensions: &[],
    filenames: &[],
    line_comments: &[],
    block_comments: &[],
    nested_comments: false,
    quotes: &[],
    char_literals: false,
};

const C_LIKE: Language =
    Language { line_comments: &["//"], block_comments: C_BLOCK, quotes: &[DQ], char_literals: true, ..BASE };

const HASH: Language = Language { line_comments: &["#"], quotes: &[DQ, SQ], ..BASE };

pub static LANGUAGES: &[Language] = &[
    Language { name: "Rust", extensions: &["rs"], nested_comments: true, quotes: &[DQ_MULTI], ..C_LIKE },
    Language { name: "C", extensions: &["c", "h"], ..C_LIKE },
    Language {
        name: "C++",
        extensions: &["cpp", "cc", "cxx", "c++", "hpp", "hh", "hxx", "h++", "inl", "ipp"],
        ..C_LIKE
    },
    Language { name: "C#", extensions: &["cs"], ..C_LIKE },
    Language { name: "Java", extensions: &["java"], quotes: &[TRIPLE_DQ, DQ], ..C_LIKE },
    Language {
        name: "Kotlin",
        extensions: &["kt", "kts"],
        nested_comments: true,
        quotes: &[TRIPLE_DQ, DQ],
        ..C_LIKE
    },
    Language {
        name: "Scala",
        extensions: &["scala", "sc"],
        nested_comments: true,
        quotes: &[TRIPLE_DQ, DQ],
        ..C_LIKE
    },
    Language { name: "Go", extensions: &["go"], quotes: &[DQ, BACKTICK_RAW], ..C_LIKE },
    Language {
        name: "Swift",
        extensions: &["swift"],
        nested_comments: true,
        quotes: &[TRIPLE_DQ, DQ],
        char_literals: false,
        ..C_LIKE
    },
    Language {
        name: "Dart",
        extensions: &["dart"],
        nested_comments: true,
        quotes: &[TRIPLE_DQ, TRIPLE_SQ, DQ, SQ],
        char_literals: false,
        ..C_LIKE
    },
    Language {
        name: "JavaScript",
        extensions: &["js", "mjs", "cjs", "jsx"],
        quotes: &[DQ, SQ, BACKTICK],
        char_literals: false,
        ..C_LIKE
    },
    Language {
        name: "TypeScript",
        extensions: &["ts", "mts", "cts", "tsx"],
        quotes: &[DQ, SQ, BACKTICK],
        char_literals: false,
        ..C_LIKE
    },
    Language { name: "Zig", extensions: &["zig"], block_comments: &[], ..C_LIKE },
    Language {
        name: "GLSL",
        extensions: &["glsl", "vert", "frag", "geom", "comp", "tesc", "tese"],
        char_literals: false,
        ..C_LIKE
    },
    Language { name: "HLSL", extensions: &["hlsl", "hlsli"], char_literals: false, ..C_LIKE },
    Language {
        name: "WGSL",
        extensions: &["wgsl"],
        nested_comments: true,
        quotes: &[],
        char_literals: false,
        ..C_LIKE
    },
    Language {
        name: "PHP",
        extensions: &["php"],
        line_comments: &["//", "#"],
        quotes: &[DQ, SQ],
        char_literals: false,
        ..C_LIKE
    },
    Language {
        name: "Python",
        extensions: &["py", "pyw", "pyi"],
        quotes: &[TRIPLE_DQ, TRIPLE_SQ, DQ, SQ],
        ..HASH
    },
    Language { name: "GDScript", extensions: &["gd"], quotes: &[TRIPLE_DQ, TRIPLE_SQ, DQ, SQ], ..HASH },
    Language {
        name: "Ruby",
        extensions: &["rb", "rake", "gemspec", "ru"],
        filenames: &["Rakefile", "Gemfile", "Guardfile"],
        ..HASH
    },
    Language { name: "Elixir", extensions: &["ex", "exs"], quotes: &[TRIPLE_DQ, DQ, SQ], ..HASH },
    Language { name: "Perl", extensions: &["pl", "pm"], ..HASH },
    Language { name: "R", extensions: &["r"], ..HASH },
    Language {
        name: "Shell",
        extensions: &["sh", "bash", "zsh", "ksh", "fish"],
        quotes: &[DQ, SQ_RAW],
        ..HASH
    },
    Language {
        name: "PowerShell",
        extensions: &["ps1", "psm1", "psd1"],
        block_comments: &[("<#", "#>")],
        quotes: &[DQ_RAW, SQ_RAW],
        ..HASH
    },
    Language {
        name: "Lua",
        extensions: &["lua"],
        line_comments: &["--"],
        block_comments: &[("--[[", "]]")],
        quotes: &[DQ, SQ],
        ..BASE
    },
    Language {
        name: "SQL",
        extensions: &["sql"],
        line_comments: &["--"],
        block_comments: C_BLOCK,
        quotes: &[SQ_RAW, DQ_RAW],
        ..BASE
    },
    Language {
        name: "Haskell",
        extensions: &["hs"],
        line_comments: &["--"],
        block_comments: &[("{-", "-}")],
        nested_comments: true,
        quotes: &[DQ],
        char_literals: true,
        ..BASE
    },
    Language { name: "HTML", extensions: &["html", "htm", "xhtml"], block_comments: HTML_BLOCK, ..BASE },
    Language {
        name: "XML",
        extensions: &["xml", "xsd", "xsl", "xslt", "xaml", "plist"],
        block_comments: HTML_BLOCK,
        ..BASE
    },
    Language { name: "CSS", extensions: &["css"], block_comments: C_BLOCK, quotes: &[DQ, SQ], ..BASE },
    Language {
        name: "SCSS",
        extensions: &["scss"],
        line_comments: &["//"],
        block_comments: C_BLOCK,
        quotes: &[DQ, SQ],
        ..BASE
    },
    Language {
        name: "Less",
        extensions: &["less"],
        line_comments: &["//"],
        block_comments: C_BLOCK,
        quotes: &[DQ, SQ],
        ..BASE
    },
    Language {
        name: "Vue",
        extensions: &["vue"],
        line_comments: &["//"],
        block_comments: &[("<!--", "-->"), ("/*", "*/")],
        quotes: &[DQ, SQ],
        ..BASE
    },
    Language {
        name: "Svelte",
        extensions: &["svelte"],
        line_comments: &["//"],
        block_comments: &[("<!--", "-->"), ("/*", "*/")],
        quotes: &[DQ, SQ],
        ..BASE
    },
    Language { name: "Markdown", extensions: &["md", "markdown", "mdx"], block_comments: HTML_BLOCK, ..BASE },
    Language {
        name: "JSON",
        extensions: &["json", "jsonc", "json5"],
        line_comments: &["//"],
        block_comments: C_BLOCK,
        quotes: &[DQ],
        ..BASE
    },
    Language { name: "YAML", extensions: &["yml", "yaml"], ..HASH },
    Language { name: "TOML", extensions: &["toml"], quotes: &[TRIPLE_DQ, TRIPLE_SQ, DQ, SQ_RAW], ..HASH },
    Language { name: "INI", extensions: &["ini", "cfg"], line_comments: &[";", "#"], ..BASE },
    Language {
        name: "Makefile",
        extensions: &["mk", "mak"],
        filenames: &["Makefile", "GNUmakefile"],
        ..HASH
    },
    Language {
        name: "Dockerfile",
        extensions: &["dockerfile"],
        filenames: &["Dockerfile", "Containerfile"],
        ..HASH
    },
    Language {
        name: "CMake",
        extensions: &["cmake"],
        filenames: &["CMakeLists.txt"],
        block_comments: &[("#[[", "]]")],
        quotes: &[DQ],
        ..HASH
    },
];

/// Finds the language for a file, or `None` if Census doesn't know it.
pub fn detect(path: &Path) -> Option<&'static Language> {
    let name = path.file_name()?.to_str()?;
    if let Some(lang) = LANGUAGES.iter().find(|l| l.filenames.iter().any(|f| f.eq_ignore_ascii_case(name))) {
        return Some(lang);
    }
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("dockerfile.") {
        return by_name("Dockerfile");
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    LANGUAGES.iter().find(|l| l.extensions.contains(&ext.as_str()))
}

pub fn by_name(name: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(p: &str) -> Option<&'static str> {
        detect(Path::new(p)).map(|l| l.name)
    }

    #[test]
    fn detects_by_extension() {
        assert_eq!(name("src/main.rs"), Some("Rust"));
        assert_eq!(name("app.tsx"), Some("TypeScript"));
        assert_eq!(name("types.d.ts"), Some("TypeScript"));
        assert_eq!(name("shader.frag"), Some("GLSL"));
        assert_eq!(name("player.gd"), Some("GDScript"));
    }

    #[test]
    fn extension_case_is_ignored() {
        assert_eq!(name("MAIN.RS"), Some("Rust"));
        assert_eq!(name("analysis.R"), Some("R"));
    }

    #[test]
    fn detects_special_file_names() {
        assert_eq!(name("Makefile"), Some("Makefile"));
        assert_eq!(name("makefile"), Some("Makefile"));
        assert_eq!(name("Dockerfile"), Some("Dockerfile"));
        assert_eq!(name("Dockerfile.dev"), Some("Dockerfile"));
        assert_eq!(name("CMakeLists.txt"), Some("CMake"));
        assert_eq!(name("Gemfile"), Some("Ruby"));
    }

    #[test]
    fn unknown_files_are_not_detected() {
        assert_eq!(name("notes.txt"), None);
        assert_eq!(name("LICENSE"), None);
        assert_eq!(name("image.png"), None);
        assert_eq!(name(".bashrc"), None);
    }

    #[test]
    fn language_names_are_unique() {
        for (i, a) in LANGUAGES.iter().enumerate() {
            assert!(!a.name.is_empty());
            for b in &LANGUAGES[i + 1..] {
                assert_ne!(a.name, b.name);
            }
        }
    }

    #[test]
    fn extensions_are_unique_and_lower_case() {
        let mut seen = std::collections::HashSet::new();
        for l in LANGUAGES {
            for e in l.extensions {
                assert_eq!(*e, e.to_ascii_lowercase(), "{e} should be lower case");
                assert!(seen.insert(*e), "extension {e} is listed twice");
            }
        }
    }
}
