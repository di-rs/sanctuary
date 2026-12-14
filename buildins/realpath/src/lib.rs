use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Resolves symbolic links. An optional missing final component is accepted in default mode.
///
/// # Errors
/// Returns filesystem errors for inaccessible or missing parents and symbolic link loops.
pub fn resolve(path: &Path, require_existing: bool) -> io::Result<PathBuf> {
    let mut name = path.to_owned();
    for _ in 0..=40 {
        match fs::metadata(&name).and_then(|_| fs::canonicalize(&name)) {
            Err(error) if !require_existing && error.kind() == io::ErrorKind::NotFound => {
                let Some(last) = name
                    .as_os_str()
                    .as_encoded_bytes()
                    .rsplit(|&b| b == b'/')
                    .find(|s| !s.is_empty())
                else {
                    return Err(error);
                };
                if matches!(last, b"." | b"..") {
                    return Err(error);
                }
                let parent = name
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."));
                let physical_parent = fs::canonicalize(parent)?;
                let leaf = physical_parent.join(name.file_name().ok_or(error)?);
                match fs::read_link(&leaf) {
                    Ok(target) => name = physical_parent.join(target),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(leaf),
                    Err(error) => return Err(error),
                }
            }
            result => return result,
        }
    }
    Err(io::Error::other("too many symbolic links"))
}

cli_schema::export_cli!(realpath);
