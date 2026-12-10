#![doc = include_str!("../README.md")]

use std::{
    env,
    io::{self, Write},
};

use unicode_general_category::{GeneralCategory, get_general_category};

pub struct EnvironmentListing {
    nul: bool,
    literal: bool,
    utf8: bool,
}

impl EnvironmentListing {
    #[must_use]
    pub fn from_environment(nul: bool) -> Self {
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .filter_map(|name| env::var(name).ok())
            .find(|value| !value.is_empty())
            .unwrap_or_default()
            .to_ascii_lowercase();
        Self {
            nul,
            literal: nul || env::var_os("QUOTING_STYLE").as_deref() == Some("literal".as_ref()),
            utf8: locale.contains("utf-8") || locale.contains("utf8"),
        }
    }

    fn printable(&self, c: char) -> bool {
        if c.is_ascii() {
            return !c.is_ascii_control();
        }
        self.utf8
            && !matches!(
                get_general_category(c),
                GeneralCategory::Control
                    | GeneralCategory::Unassigned
                    | GeneralCategory::LineSeparator
                    | GeneralCategory::ParagraphSeparator
            )
    }

    /// Write one name/value pair and its terminator.
    ///
    /// # Errors
    /// Returns an error if writing the record fails.
    pub fn write_record(&self, out: &mut impl Write, name: &[u8], value: &[u8]) -> io::Result<()> {
        self.write_word(out, name)?;
        out.write_all(b"=")?;
        if !value.is_empty() {
            self.write_word(out, value)?;
        }
        out.write_all(if self.nul { b"\0" } else { b"\n" })
    }

    fn write_word(&self, out: &mut impl Write, word: &[u8]) -> io::Result<()> {
        if self.literal {
            return out.write_all(word);
        }
        let printable =
            std::str::from_utf8(word).is_ok_and(|s| s.chars().all(|c| self.printable(c)));
        let punctuation = b" !\"$&'()*;<=>?[\\^`|";
        let quote = word.is_empty()
            || matches!(word, b"{" | b"}")
            || word.first().is_some_and(|b| b"#~".contains(b))
            || word.iter().any(|b| punctuation.contains(b));
        if printable && !quote {
            return out.write_all(word);
        }
        if printable
            && word.contains(&b'\'')
            && word.iter().enumerate().all(|(i, b)| {
                !b.is_ascii()
                    || b.is_ascii_alphanumeric()
                    || b" '%+,-./:@]_".contains(b)
                    || (i == 0 && b"#~".contains(b))
            })
        {
            out.write_all(b"\"")?;
            out.write_all(word)?;
            return out.write_all(b"\"");
        }

        out.write_all(b"'")?;
        let mut escaping = false;
        for chunk in word.utf8_chunks() {
            for c in chunk.valid().chars() {
                let mut buf = [0; 4];
                let bytes = c.encode_utf8(&mut buf).as_bytes();
                if self.printable(c) {
                    if c == '\'' {
                        out.write_all(b"'\\''")?;
                    } else {
                        if escaping {
                            out.write_all(b"''")?;
                        }
                        out.write_all(bytes)?;
                    }
                    escaping = false;
                } else {
                    write_escaped(out, bytes, &mut escaping)?;
                }
            }
            write_escaped(out, chunk.invalid(), &mut escaping)?;
        }
        out.write_all(b"'")
    }
}

fn write_escaped(out: &mut impl Write, bytes: &[u8], escaping: &mut bool) -> io::Result<()> {
    for &byte in bytes {
        if !*escaping {
            out.write_all(b"'$'")?;
            *escaping = true;
        }
        let escape = match byte {
            7 => b'a',
            8 => b'b',
            b'\t' => b't',
            b'\n' => b'n',
            11 => b'v',
            12 => b'f',
            b'\r' => b'r',
            _ => {
                write!(out, "\\{byte:03o}")?;
                continue;
            }
        };
        out.write_all(&[b'\\', escape])?;
    }
    Ok(())
}
