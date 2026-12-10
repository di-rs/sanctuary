#![doc = include_str!("../README.md")]

use std::{
    fs::File,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
};

/// Invoke a reader for each operand, in order.
///
/// # Errors
///
/// Returns the first input or callback error.
pub fn for_each(
    paths: &[PathBuf],
    mut consume: impl FnMut(&mut dyn BufRead) -> io::Result<()>,
) -> io::Result<()> {
    let mut stdin = io::stdin().lock();
    if paths.is_empty() {
        return consume(&mut stdin);
    }
    for path in paths {
        if path == Path::new("-") {
            consume(&mut stdin)?;
        } else {
            let file = File::open(path).map_err(|error| {
                io::Error::new(error.kind(), format!("{}: {error}", path.display()))
            })?;
            consume(&mut BufReader::new(file))?;
        }
    }
    Ok(())
}

pub fn named_inputs(
    paths: &[PathBuf],
) -> impl Iterator<Item = (Option<&Path>, io::Result<Box<dyn BufRead>>)> {
    paths
        .is_empty()
        .then_some(None)
        .into_iter()
        .chain(paths.iter().map(|path| Some(path.as_path())))
        .map(|name| {
            let reader: io::Result<Box<dyn BufRead>> = match name {
                Some(path) if path != Path::new("-") => File::open(path)
                    .map(|file| -> Box<dyn BufRead> { Box::new(BufReader::new(file)) }),
                _ => Ok(Box::new(io::stdin().lock())),
            };
            (name, reader)
        })
}
