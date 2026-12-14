//! Extract directory names from Unix path bytes.

fn trim_slashes(mut path: &[u8]) -> &[u8] {
    while let Some(rest) = path.strip_suffix(b"/") {
        path = rest;
    }
    path
}

/// Return the directory portion, preserving literal dot components.
#[must_use]
pub fn dirname(path: &[u8]) -> &[u8] {
    let trimmed = trim_slashes(path);
    if trimmed.is_empty() && !path.is_empty() {
        return b"/";
    }
    let Some(parent) = trimmed.rsplitn(2, |byte| *byte == b'/').nth(1) else {
        return b".";
    };
    let parent = trim_slashes(parent);
    if parent.is_empty() { b"/" } else { parent }
}

cli_schema::export_cli!(dirname);
