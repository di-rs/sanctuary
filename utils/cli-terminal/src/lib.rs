#![doc = include_str!("../README.md")]

use std::io::{self, Write};
use terminfo::{
    Database, Expand, Value,
    expand::{Context, Parameter},
    names,
};

/// Open the entry selected by the explicit terminal or the TERM environment variable.
/// # Errors
/// Returns the tput status and diagnostic when the entry is missing or invalid.
pub fn load(name: Option<&str>) -> Result<Database, (u8, String)> {
    let name = name.map_or_else(|| std::env::var("TERM").unwrap_or_default(), str::to_owned);
    if name.is_empty() {
        return Err((2, "No value for $TERM and no -T specified".into()));
    }
    if name == "." || name == ".." || name.contains('/') {
        return Err((3, format!("unknown terminal {name:?}")));
    }
    Database::from_name(&name).map_err(|_| (3, format!("unknown terminal {name:?}")))
}

fn sequence(bytes: &[u8], params: &[Parameter], out: &mut impl Write) -> io::Result<()> {
    let mut expanded = Vec::new();
    if params.is_empty() {
        expanded.extend_from_slice(bytes);
    } else {
        bytes
            .expand(&mut expanded, params, &mut Context::default())
            .map_err(io::Error::other)?;
    }
    let mut rest = expanded.as_slice();
    while let Some(at) = rest.windows(2).position(|p| p == b"$<") {
        let (prefix, marker) = rest.split_at(at);
        out.write_all(prefix)?;
        let Some(end) = marker.iter().position(|c| *c == b'>') else {
            return out.write_all(marker);
        };
        let bound = end.saturating_add(1);
        if !marker.get(2..end).is_some_and(|content| {
            !content.is_empty()
                && content
                    .iter()
                    .all(|b| b.is_ascii_digit() || matches!(*b, b'.' | b'*' | b'/'))
        }) {
            out.write_all(marker.get(..bound).unwrap_or_default())?;
        }
        rest = marker.get(bound..).unwrap_or_default();
    }
    out.write_all(rest)
}

/// Emit the terminal's screen and optional scrollback capabilities.
/// # Errors
/// Propagates capability expansion and output errors.
pub fn clear(db: &Database, scrollback: bool, out: &mut impl Write) -> io::Result<bool> {
    let Some(Value::String(clear)) = db.raw("clear") else {
        return Ok(false);
    };
    sequence(clear, &[], out)?;
    if scrollback && let Some(Value::String(extra)) = db.raw("E3") {
        sequence(extra, &[], out)?;
    }
    Ok(true)
}

/// Write a capability value and return the corresponding tput status.
/// # Errors
/// Rejects excessive arguments, invalid expansions and failed writes.
pub fn capability(
    db: &Database,
    cap: &str,
    params: &[String],
    out: &mut impl Write,
) -> io::Result<u8> {
    if params.len() > 9 {
        return Err(io::Error::other("at most nine parameters are accepted"));
    }
    if cap == "longname" {
        out.write_all(db.description().as_bytes())?;
        return Ok(0);
    }
    if cap == "clear" {
        return Ok(u8::from(!clear(db, true, out)?));
    }
    match db.raw(cap) {
        Some(Value::True) => Ok(0),
        Some(Value::Number(n)) => {
            writeln!(out, "{n}")?;
            Ok(0)
        }
        Some(Value::String(bytes)) => {
            let full = names::ALIASES.get(cap).copied().unwrap_or(cap);
            let params: Vec<_> = params
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    // ncurses defines the second argument of these keys as text,
                    // and pkey_plab also accepts a third text argument.
                    if matches!(
                        (full, index),
                        (
                            "pkey_key" | "pkey_local" | "pkey_xmit" | "plab_norm" | "pkey_plab",
                            1
                        ) | ("pkey_plab", 2)
                    ) {
                        Parameter::String(value.as_bytes().to_vec())
                    } else {
                        value.parse::<i32>().map_or_else(
                            |_| Parameter::String(value.as_bytes().to_vec()),
                            Parameter::Number,
                        )
                    }
                })
                .collect();
            sequence(bytes, &params, out)?;
            Ok(0)
        }
        None => {
            let full = names::ALIASES.get(cap).copied().unwrap_or(cap);
            if names::NUMBER.values().any(|name| *name == full) {
                writeln!(out, "-1")?;
                return Ok(0);
            }
            if names::BOOLEAN
                .values()
                .chain(names::STRING.values())
                .any(|name| *name == full)
            {
                Ok(1)
            } else {
                Ok(4)
            }
        }
    }
}
