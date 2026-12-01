//! Sorts each line of a file into code, comment or blank.
//!
//! Rules:
//! - A line with only whitespace is blank, even inside a block comment or string.
//! - A line with any code on it is code, even if it also has a comment.
//! - A line with only comment text is a comment.
//! - Comment markers inside string literals are ignored.

use crate::lang::Language;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LineCounts {
    pub code: u64,
    pub comment: u64,
    pub blank: u64,
}

impl LineCounts {
    pub fn total(&self) -> u64 {
        self.code + self.comment + self.blank
    }

    pub fn add(&mut self, other: LineCounts) {
        self.code += other.code;
        self.comment += other.comment;
        self.blank += other.blank;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Code,
    /// Inside block comment `idx` of the language, `depth` levels deep.
    Block {
        idx: usize,
        depth: u32,
    },
    /// Inside string literal `idx` of the language.
    Str {
        idx: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Code,
    Comment,
    Blank,
}

/// Counts the lines of `src`. Handles `\n` and `\r\n` endings and a missing final newline.
pub fn count(src: &[u8], lang: &Language) -> LineCounts {
    let mut counts = LineCounts::default();
    let mut state = State::Code;
    let mut lines = src.split(|&b| b == b'\n').peekable();
    while let Some(line) = lines.next() {
        // The piece after a final newline is not a line.
        if line.is_empty() && lines.peek().is_none() {
            break;
        }
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        match classify(line, lang, &mut state) {
            Kind::Code => counts.code += 1,
            Kind::Comment => counts.comment += 1,
            Kind::Blank => counts.blank += 1,
        }
    }
    counts
}

fn classify(line: &[u8], lang: &Language, state: &mut State) -> Kind {
    let mut code = false;
    let mut comment = false;
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        match *state {
            State::Block { idx, depth } => {
                let (open, close) = lang.block_comments[idx];
                if lang.nested_comments && rest.starts_with(open.as_bytes()) {
                    *state = State::Block { idx, depth: depth + 1 };
                    comment = true;
                    i += open.len();
                } else if rest.starts_with(close.as_bytes()) {
                    *state = if depth <= 1 { State::Code } else { State::Block { idx, depth: depth - 1 } };
                    comment = true;
                    i += close.len();
                } else {
                    comment |= !rest[0].is_ascii_whitespace();
                    i += 1;
                }
            }
            State::Str { idx } => {
                let quote = lang.quotes[idx];
                if quote.escapes && rest[0] == b'\\' {
                    code = true;
                    i += 2;
                } else if rest.starts_with(quote.close.as_bytes()) {
                    *state = State::Code;
                    code = true;
                    i += quote.close.len();
                } else {
                    code |= !rest[0].is_ascii_whitespace();
                    i += 1;
                }
            }
            State::Code => {
                let b = rest[0];
                if b.is_ascii_whitespace() {
                    i += 1;
                    continue;
                }
                // Block openers are checked first: Lua's `--[[` starts with its line marker `--`.
                if let Some(idx) =
                    lang.block_comments.iter().position(|(o, _)| rest.starts_with(o.as_bytes()))
                {
                    *state = State::Block { idx, depth: 1 };
                    comment = true;
                    i += lang.block_comments[idx].0.len();
                    continue;
                }
                if lang.line_comments.iter().any(|t| rest.starts_with(t.as_bytes())) {
                    comment = true;
                    break;
                }
                code = true;
                if lang.char_literals && b == b'\'' {
                    if let Some(len) = char_literal_len(rest) {
                        i += len;
                        continue;
                    }
                }
                if let Some(idx) = lang.quotes.iter().position(|q| rest.starts_with(q.open.as_bytes())) {
                    *state = State::Str { idx };
                    i += lang.quotes[idx].open.len();
                    continue;
                }
                i += 1;
            }
        }
    }
    // A string that can't span lines ends here, so a stray quote can't swallow the rest of the file.
    if let State::Str { idx } = *state {
        if !lang.quotes[idx].multiline {
            *state = State::Code;
        }
    }
    if code {
        Kind::Code
    } else if comment {
        Kind::Comment
    } else {
        Kind::Blank
    }
}

/// Length of a character literal such as `'a'`, `'é'` or `'\n'` at the start of `rest`,
/// or `None` if the quote is something else (a Rust lifetime like `'a`).
fn char_literal_len(rest: &[u8]) -> Option<usize> {
    let first = *rest.get(1)?;
    if first == b'\\' {
        // Skip the escaped character itself, then find the closing quote: '\'' '\n' '\u{1F600}'.
        let pos = rest.iter().skip(3).take(12).position(|&b| b == b'\'')?;
        return Some(3 + pos + 1);
    }
    let width = match first {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    };
    (rest.get(1 + width) == Some(&b'\'')).then_some(width + 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::by_name;

    fn run(lang: &str, src: &str) -> (u64, u64, u64) {
        let c = count(src.as_bytes(), by_name(lang).unwrap());
        (c.code, c.comment, c.blank)
    }

    #[test]
    fn empty_file_has_no_lines() {
        assert_eq!(run("Rust", ""), (0, 0, 0));
    }

    #[test]
    fn final_newline_is_optional() {
        assert_eq!(run("Rust", "a\nb"), (2, 0, 0));
        assert_eq!(run("Rust", "a\nb\n"), (2, 0, 0));
        assert_eq!(run("Rust", "a\n\n"), (1, 0, 1));
    }

    #[test]
    fn whitespace_lines_are_blank() {
        assert_eq!(run("Rust", "fn a() {}\n   \n\t\n\nfn b() {}\n"), (2, 0, 3));
    }

    #[test]
    fn crlf_line_endings() {
        assert_eq!(run("Rust", "let a = 1;\r\n\r\n// note\r\n"), (1, 1, 1));
    }

    #[test]
    fn line_and_block_comments() {
        let src = "// one\n/* two\n   three */\nlet x = 1; // trailing\n/// doc\n";
        assert_eq!(run("Rust", src), (1, 4, 0));
    }

    #[test]
    fn code_after_block_comment_counts_as_code() {
        assert_eq!(run("C", "/* note */ int x;\n"), (1, 0, 0));
        assert_eq!(run("C", "/* a\n b */ int x;\n"), (1, 1, 0));
    }

    #[test]
    fn blank_line_inside_block_comment_is_blank() {
        assert_eq!(run("C", "/*\n\n*/\n"), (0, 2, 1));
    }

    #[test]
    fn nesting_depends_on_language() {
        let src = "/* a /* b */\nint x;\n*/\n";
        // C: the comment ends at the first */, so the last two lines are code.
        assert_eq!(run("C", src), (2, 1, 0));
        // Rust: comments nest, so all three lines are one comment.
        assert_eq!(run("Rust", src), (0, 3, 0));
    }

    #[test]
    fn comment_markers_inside_strings_are_code() {
        assert_eq!(run("Rust", "let url = \"http://example.com\";\n"), (1, 0, 0));
        assert_eq!(run("C", "char *s = \"/* not a comment\";\nint y;\n"), (2, 0, 0));
        assert_eq!(run("Python", "x = '# not a comment'\n# real\n"), (1, 1, 0));
    }

    #[test]
    fn escaped_quotes_stay_inside_the_string() {
        assert_eq!(run("C", "char *s = \"a \\\" // still string\";\n// c\n"), (1, 1, 0));
    }

    #[test]
    fn rust_char_literals_and_lifetimes() {
        let src = "let q = '\"'; // quote char\n// after\nfn f<'a>(x: &'a str) {}\n// end\nlet e = '\\'';\nlet u = '\\u{1F600}';\nlet é = 'é';\n";
        assert_eq!(run("Rust", src), (5, 2, 0));
    }

    #[test]
    fn rust_multiline_string_hides_comment_markers() {
        let src = "let s = \"first\n// inside the string\n\";\n// real\n";
        assert_eq!(run("Rust", src), (3, 1, 0));
    }

    #[test]
    fn python_docstrings_are_code() {
        let src =
            "def f():\n    \"\"\"Doc.\n\n    # not a comment\n    \"\"\"\n    # real comment\n    return 1\n";
        assert_eq!(run("Python", src), (5, 1, 1));
    }

    #[test]
    fn js_template_literal_spans_lines() {
        let src = "const s = `\n// inside\n`;\n// real\n";
        assert_eq!(run("JavaScript", src), (3, 1, 0));
    }

    #[test]
    fn unterminated_single_line_string_does_not_leak() {
        assert_eq!(run("Shell", "echo \"oops\n# comment\n"), (1, 1, 0));
    }

    #[test]
    fn html_comments() {
        assert_eq!(run("HTML", "<!-- a\nb -->\n<p>hi</p>\n"), (1, 2, 0));
    }

    #[test]
    fn lua_block_before_line_comment() {
        assert_eq!(run("Lua", "--[[ block\nstill block ]]\n-- line\nprint(1)\n"), (1, 3, 0));
    }

    #[test]
    fn haskell_nested_comments() {
        assert_eq!(run("Haskell", "{- a {- b -} c -}\nmain = pure ()\n"), (1, 1, 0));
    }

    #[test]
    fn powershell_block_comments() {
        assert_eq!(run("PowerShell", "<#\n.SYNOPSIS\n#>\nWrite-Host 'hi' # greet\n"), (1, 3, 0));
    }

    #[test]
    fn non_utf8_bytes_are_fine() {
        let src = b"int x; // \xff\xfe\n/* \x80 */\n";
        let c = count(src, by_name("C").unwrap());
        assert_eq!((c.code, c.comment, c.blank), (1, 1, 0));
    }
}
