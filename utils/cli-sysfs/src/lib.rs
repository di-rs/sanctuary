#![doc = include_str!("../README.md")]
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[must_use]
pub fn attribute(path: &Path, name: &str) -> String {
    fs::read_to_string(path.join(name)).map_or_else(|_| String::new(), |s| s.trim().to_owned())
}

/// # Errors
/// Returns an error when the directory or its entries cannot be read.
pub fn names(root: &Path) -> io::Result<Vec<String>> {
    let mut names = fs::read_dir(root)?
        .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>, _>>()?;
    names.sort_unstable();
    Ok(names)
}

#[must_use]
pub fn size(bytes: u64, exact: bool) -> String {
    if exact {
        return bytes.to_string();
    }
    let (shift, label) = [
        (60, "E"),
        (50, "P"),
        (40, "T"),
        (30, "G"),
        (20, "M"),
        (10, "K"),
    ]
    .into_iter()
    .find(|(shift, _)| bytes >= 1u64 << shift)
    .unwrap_or((0, "B"));
    let whole = bytes >> shift;
    let unit = 1u64 << shift;
    let remainder = bytes & unit.saturating_sub(1);
    let decimal = u128::from(remainder)
        .saturating_mul(10)
        .saturating_add(u128::from(unit / 2))
        >> shift;
    match decimal {
        0 => format!("{whole}{label}"),
        10 => format!("{}{label}", whole.saturating_add(1)),
        _ => format!("{whole}.{decimal}{label}"),
    }
}

/// # Errors
/// Returns an error if the output stream cannot be written.
pub fn table(
    out: &mut impl Write,
    header: &[String],
    rows: &[Vec<String>],
    numeric: &[bool],
    raw: bool,
    headings: bool,
) -> io::Result<()> {
    let mut widths: Vec<_> = header
        .iter()
        .map(|s| if headings { s.len() } else { 0 })
        .collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.len());
        }
    }
    for row in headings
        .then_some(header)
        .into_iter()
        .chain(rows.iter().map(Vec::as_slice))
    {
        for (i, ((cell, &width), &right)) in row.iter().zip(&widths).zip(numeric).enumerate() {
            if i > 0 {
                out.write_all(b" ")?;
            }
            if raw {
                out.write_all(cell.as_bytes())?;
            } else if right {
                write!(out, "{cell:>width$}")?;
            } else if i.saturating_add(1) < header.len() {
                write!(out, "{cell:<width$}")?;
            } else {
                out.write_all(cell.as_bytes())?;
            }
        }
        out.write_all(b"\n")?;
    }
    Ok(())
}
