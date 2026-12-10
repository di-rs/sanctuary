pub struct Kind {
    pub description: String,
    pub mime: &'static str,
    pub encoding: &'static str,
}

impl Kind {
    pub fn new(description: impl Into<String>, mime: &'static str, encoding: &'static str) -> Self {
        Self {
            description: description.into(),
            mime,
            encoding,
        }
    }
}

fn encoding(bytes: &[u8]) -> &'static str {
    if bytes
        .iter()
        .any(|&b| b < 32 && !matches!(b, 7..=13 | 27) || b == 127)
    {
        return "binary";
    }
    if bytes.is_ascii() {
        "us-ascii"
    } else if std::str::from_utf8(bytes).is_ok() {
        "utf-8"
    } else if bytes.iter().any(|b| (0x80..=0x9f).contains(b)) {
        "unknown-8bit"
    } else {
        "iso-8859-1"
    }
}

fn image(bytes: &[u8]) -> Option<Kind> {
    if let [
        137,
        b'P',
        b'N',
        b'G',
        13,
        10,
        26,
        10,
        0,
        0,
        0,
        13,
        b'I',
        b'H',
        b'D',
        b'R',
        a,
        b,
        c,
        d,
        e,
        f,
        g,
        h,
        depth,
        color,
        _,
        _,
        interlace,
        ..,
    ] = bytes
    {
        let width = u32::from_be_bytes([*a, *b, *c, *d]);
        let height = u32::from_be_bytes([*e, *f, *g, *h]);
        let format = match color {
            0 => "grayscale",
            2 => "color RGB",
            3 => "colormap",
            4 => "gray+alpha",
            6 => "color RGBA",
            _ => "unknown",
        };
        let inter = if *interlace == 0 {
            "non-interlaced"
        } else {
            "interlaced"
        };
        return Some(Kind::new(
            format!("PNG image data, {width} x {height}, {depth}-bit/{format}, {inter}"),
            "image/png",
            "binary",
        ));
    }
    if let [b'G', b'I', b'F', b'8', v, b'a', a, b, c, d, ..] = bytes
        && matches!(v, b'7' | b'9')
    {
        let width = u16::from_le_bytes([*a, *b]);
        let height = u16::from_le_bytes([*c, *d]);
        return Some(Kind::new(
            format!(
                "GIF image data, version 8{}a, {width} x {height}",
                char::from(*v)
            ),
            "image/gif",
            "binary",
        ));
    }
    None
}

fn binary(bytes: &[u8], enc: &'static str) -> Option<Kind> {
    if let Some(kind) = image(bytes) {
        return Some(kind);
    }
    if let [b'%', b'P', b'D', b'F', b'-', major, b'.', minor, ..] = bytes
        && major.is_ascii_digit()
        && minor.is_ascii_digit()
    {
        return Some(Kind::new(
            format!(
                "PDF document, version {}.{}",
                char::from(*major),
                char::from(*minor)
            ),
            "application/pdf",
            enc,
        ));
    }
    let (name, mime) = if bytes.starts_with(b"PK\x05\x06") {
        ("Zip archive data (empty)", "application/zip")
    } else if bytes.starts_with(b"PK\x03\x04") {
        ("Zip archive data", "application/zip")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        ("JPEG image data", "image/jpeg")
    } else if bytes.starts_with(b"\x1f\x8b\x08") {
        ("gzip compressed data", "application/gzip")
    } else if bytes.starts_with(b"\xfd7zXZ\0") {
        ("XZ compressed data", "application/x-xz")
    } else if bytes.starts_with(b"BZh") {
        ("bzip2 compressed data", "application/x-bzip2")
    } else if bytes.starts_with(b"\x28\xb5\x2f\xfd") {
        ("Zstandard compressed data", "application/zstd")
    } else if bytes.starts_with(b"!<arch>\n") {
        ("current ar archive", "application/x-archive")
    } else if bytes.get(257..262) == Some(b"ustar") {
        ("POSIX tar archive", "application/x-tar")
    } else if bytes.starts_with(b"SQLite format 3\0") {
        ("SQLite 3.x database", "application/vnd.sqlite3")
    } else if bytes.starts_with(b"\x7fELF") {
        let desc = match bytes.get(4) {
            Some(1) => "ELF 32-bit object",
            Some(2) => "ELF 64-bit object",
            _ => "ELF object",
        };
        let type_bytes = bytes.get(16..18).and_then(|s| <[u8; 2]>::try_from(s).ok());
        let tag = type_bytes.map(|word| {
            if bytes.get(5) == Some(&2) {
                u16::from_be_bytes(word)
            } else {
                u16::from_le_bytes(word)
            }
        });
        (
            desc,
            match tag {
                Some(1) => "application/x-object",
                Some(2) => "application/x-executable",
                Some(3) => "application/x-sharedlib",
                Some(4) => "application/x-coredump",
                _ => "application/octet-stream",
            },
        )
    } else if bytes.starts_with(b"\0asm\x01\0\0\0") {
        (
            "WebAssembly (wasm) binary module version 0x1 (MVP)",
            "application/wasm",
        )
    } else {
        return None;
    };
    Some(Kind::new(name, mime, enc))
}

fn interpreter(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    let first =
        std::str::from_utf8(bytes.strip_prefix(b"#!")?.split(|&b| b == b'\n').next()?).ok()?;
    let mut words = first.split_ascii_whitespace();
    let first = words.next()?;
    let name = first.rsplit('/').next()?;
    let program = if name == "env" {
        words.find(|word| !word.starts_with('-'))?
    } else {
        name
    };
    Some(match program {
        "sh" => ("POSIX shell", "text/x-shellscript"),
        "bash" => ("Bourne-Again shell", "text/x-shellscript"),
        "zsh" => ("Paul Falstad's zsh", "text/x-shellscript"),
        s if s.starts_with("python") => ("Python", "text/x-script.python"),
        "ruby" => ("Ruby", "text/x-ruby"),
        "perl" => ("Perl", "text/x-perl"),
        _ => return None,
    })
}

pub fn identify(bytes: &[u8]) -> Kind {
    if bytes.is_empty() {
        return Kind::new("empty", "inode/x-empty", "binary");
    }
    if bytes.len() == 1 {
        return Kind::new(
            "very short file (no magic)",
            "application/octet-stream",
            "binary",
        );
    }
    let enc = encoding(bytes);
    if let Some(kind) = binary(bytes, enc) {
        return kind;
    }
    let desc = match enc {
        "us-ascii" => "ASCII text",
        "utf-8" => "Unicode text, UTF-8 text",
        "iso-8859-1" => "ISO-8859 text",
        "unknown-8bit" => "Non-ISO extended-ASCII text",
        _ => return Kind::new("data", "application/octet-stream", "binary"),
    };
    if let Some((name, mime)) = interpreter(bytes) {
        let description = if name == "Perl" {
            String::from("Perl script text executable")
        } else {
            format!("{name} script, {desc} executable")
        };
        return Kind::new(description, mime, enc);
    }
    if matches!(
        bytes.iter().find(|b| !b.is_ascii_whitespace()),
        Some(b'{' | b'[')
    ) && serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
    {
        return Kind::new("JSON data", "application/json", enc);
    }
    let endings = if !bytes.contains(&b'\n') && !bytes.contains(&b'\r') {
        ", with no line terminators"
    } else if bytes.windows(2).any(|w| w == b"\r\n") {
        ", with CRLF line terminators"
    } else if bytes.contains(&b'\r') && !bytes.contains(&b'\n') {
        ", with CR line terminators"
    } else {
        ""
    };
    Kind::new(format!("{desc}{endings}"), "text/plain", enc)
}
