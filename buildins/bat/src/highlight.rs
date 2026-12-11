use std::{
    io::{self, Write},
    path::Path,
    str::FromStr,
};
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Text,
    Rust,
    Python,
    Shell,
    Json,
    JavaScript,
    C,
}

impl FromStr for Language {
    type Err = String;
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name.to_ascii_lowercase().as_str() {
            "txt" | "text" | "plain text" => Ok(Self::Text),
            "rs" | "rust" => Ok(Self::Rust),
            "py" | "python" => Ok(Self::Python),
            "sh" | "bash" | "zsh" | "shell" => Ok(Self::Shell),
            "json" => Ok(Self::Json),
            "js" | "jsx" | "javascript" | "ts" | "tsx" | "typescript" => Ok(Self::JavaScript),
            "c" | "cpp" | "c++" | "cc" | "h" | "hpp" => Ok(Self::C),
            _ => Err(format!("unknown language {name}")),
        }
    }
}
impl Language {
    pub fn detect(path: &Path) -> Self {
        path.extension()
            .and_then(|e| e.to_str())
            .and_then(|s| s.parse().ok())
            .unwrap_or_default()
    }
    fn keyword(self, s: &[u8]) -> bool {
        let words = match self {
            Self::Text => "",
            Self::Json => "true false null",
            Self::Rust => {
                "as async await break const continue crate else enum false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type use where while"
            }
            Self::Python => {
                "and as assert async await break class continue def del elif else except False finally for from if import in is lambda None not or pass raise return True try while with yield"
            }
            Self::Shell => {
                "case do done elif else esac export fi for function if in local return then until while"
            }
            Self::JavaScript => {
                "async await break case class const continue default else enum export false for function if import let new null return static switch throw true try var while"
            }
            Self::C => {
                "break case char const continue default double else enum float for if int long return static struct switch typedef void while"
            }
        };
        words
            .split_ascii_whitespace()
            .any(|word| word.as_bytes() == s)
    }
}
fn string_len(s: &[u8], quote: u8) -> usize {
    let mut escaped = false;
    for (i, &b) in s.iter().enumerate().skip(1) {
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == quote {
            return i.saturating_add(1);
        }
    }
    s.len()
}
#[derive(Default)]
pub struct Lexer {
    block_comment: bool,
}
impl Lexer {
    pub fn line(
        &mut self,
        mut s: &[u8],
        language: Language,
        out: &mut impl Write,
    ) -> io::Result<()> {
        if language == Language::Text {
            return out.write_all(s);
        }
        let hash = matches!(language, Language::Shell | Language::Python);
        let slash = matches!(
            language,
            Language::C | Language::JavaScript | Language::Rust
        );
        while let Some(&first) = s.first() {
            let (size, color) = if self.block_comment || (slash && s.starts_with(b"/*")) {
                let skip = if self.block_comment { 0 } else { 2 };
                let end = s
                    .windows(2)
                    .enumerate()
                    .skip(skip)
                    .find(|(_, pair)| *pair == b"*/")
                    .map(|(i, _)| i.saturating_add(2));
                self.block_comment = end.is_none();
                (end.unwrap_or(s.len()), b"\x1b[90m".as_slice())
            } else if (hash && first == b'#') || (slash && s.starts_with(b"//")) {
                (s.len(), b"\x1b[90m".as_slice())
            } else if matches!(first, b'"' | b'\'' | b'`') {
                (string_len(s, first), b"\x1b[32m".as_slice())
            } else if first.is_ascii_alphanumeric() || first == b'_' {
                let n = s
                    .iter()
                    .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                    .count();
                let color: &[u8] = if first.is_ascii_digit() {
                    b"\x1b[36m".as_slice()
                } else if language.keyword(s.get(..n).unwrap_or_default()) {
                    b"\x1b[35m"
                } else {
                    b""
                };
                (n, color)
            } else {
                (1, b"".as_slice())
            };
            let (token, rest) = s.split_at(size);
            if !color.is_empty() {
                out.write_all(color)?;
            }
            out.write_all(token)?;
            if !color.is_empty() {
                out.write_all(b"\x1b[0m")?;
            }
            s = rest;
        }
        Ok(())
    }
}
