use regex::Regex;
use std::{
    io::{BufRead, Write},
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("{0} is a directory")]
    DirectryWithNonRecursive(String),
    #[error("{0} doesn't exists")]
    PathNotExists(String),
    #[error("{}", traversal_message(.0))]
    WalkDirError(#[from] walkdir::Error),
}

fn traversal_message(error: &walkdir::Error) -> String {
    if let (Some(path), Some(cause)) = (error.path(), error.io_error()) {
        format!("IO error for operation on {}: {cause}", path.display())
    } else {
        error.to_string()
    }
}

#[must_use]
pub fn find_files(paths: &[PathBuf], recursive: bool) -> Vec<Result<PathBuf, ParseError>> {
    let mut files = Vec::new();

    for path in paths {
        if path == Path::new("-") {
            files.push(Ok(path.clone()));
            continue;
        }

        match path.metadata() {
            Ok(metadata) if !metadata.is_dir() => files.push(Ok(path.clone())),
            Ok(_) if recursive => files.extend(walk_dir_tree(path)),
            Ok(_) => files.push(Err(ParseError::DirectryWithNonRecursive(
                path.display().to_string(),
            ))),
            Err(_) => files.push(Err(ParseError::PathNotExists(path.display().to_string()))),
        }
    }
    files
}

fn walk_dir_tree(dir: &Path) -> impl Iterator<Item = Result<PathBuf, ParseError>> {
    WalkDir::new(dir)
        .max_open(10)
        .into_iter()
        .skip(1)
        .filter_map(|entry| match entry {
            Ok(entry) if entry.file_type().is_dir() => None,
            Ok(entry) => Some(Ok(entry.into_path())),
            Err(error) => Some(Err(ParseError::WalkDirError(error))),
        })
}

/// Writes every selected line with its original line ending.
///
/// # Errors
/// Returns input and output errors.
pub fn find_matches(
    reader: impl BufRead,
    writer: impl Write,
    pattern: &Regex,
    invert: bool,
) -> std::io::Result<()> {
    search(reader, writer, pattern, invert, false).map(|_| ())
}

/// Writes the number of selected lines.
///
/// # Errors
/// Returns input and output errors.
pub fn count_matches(
    reader: impl BufRead,
    writer: impl Write,
    pattern: &Regex,
    invert: bool,
) -> std::io::Result<()> {
    search(reader, writer, pattern, invert, true).map(|_| ())
}

/// Writes the selected lines or their count and reports whether any line was selected.
///
/// # Errors
/// Returns input and output errors.
pub fn search(
    mut reader: impl BufRead,
    mut writer: impl Write,
    pattern: &Regex,
    invert: bool,
    count_only: bool,
) -> std::io::Result<bool> {
    let mut count = 0_usize;
    let mut line = String::new();
    while reader.read_line(&mut line)? != 0 {
        if pattern.is_match(line.strip_suffix('\n').unwrap_or(&line)) != invert {
            count = count.saturating_add(1);
            if !count_only {
                writer.write_all(line.as_bytes())?;
            }
            log::debug!("matched input line");
        }
        line.clear();
    }
    if count_only {
        writeln!(writer, "{count}")?;
    }
    Ok(count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use regex::RegexBuilder;
    use std::{error::Error, io::Cursor};

    #[test]
    fn find_files_one_file() -> Result<(), Box<dyn Error>> {
        let files = find_files(&["./tests/inputs/fox.txt".into()], false);
        let files = files.into_iter().collect::<Result<Vec<_>, _>>()?;
        assert_eq!(files, vec![PathBuf::from("./tests/inputs/fox.txt")]);
        Ok(())
    }

    #[test]
    fn find_files_non_recursive_directory() {
        let files = find_files(&["./tests/inputs".into()], false);
        assert!(matches!(files.as_slice(), [Err(error)]
            if error.to_string() == "./tests/inputs is a directory"));
    }

    #[test]
    fn find_files_in_directory() -> Result<(), Box<dyn Error>> {
        let files = find_files(&["./tests/inputs".into()], true);
        let mut files = files.into_iter().collect::<Result<Vec<_>, _>>()?;
        files.sort();

        assert_eq!(files.len(), 4);
        assert_eq!(
            files,
            vec![
                PathBuf::from("./tests/inputs/bustle.txt"),
                PathBuf::from("./tests/inputs/empty.txt"),
                PathBuf::from("./tests/inputs/fox.txt"),
                PathBuf::from("./tests/inputs/nobody.txt"),
            ]
        );
        Ok(())
    }

    #[test]
    fn find_files_bad_file() {
        let files = find_files(&["./tests/file/doesnt/exists".into()], true);

        assert!(
            matches!(files.as_slice(), [Err(ParseError::PathNotExists(path))]
            if path == "./tests/file/doesnt/exists")
        );
    }

    #[test]
    fn find_a_match() -> Result<(), Box<dyn Error>> {
        let mut result = Vec::new();
        let text = b"lorem ipsum\ndelor sit amet";
        let pattern = Regex::new("lo*rem")?;

        find_matches(Cursor::new(&text), &mut result, &pattern, false)?;

        assert_eq!(result, b"lorem ipsum\n");
        Ok(())
    }

    #[test]
    fn find_another_match() -> Result<(), Box<dyn Error>> {
        let mut result = Vec::new();
        let text = b"Lorem\nIpsum\r\nDOLOR";
        #[allow(
            clippy::trivial_regex,
            reason = "Exercise the Regex-based search API with a literal pattern."
        )]
        let pattern = Regex::new("or")?;

        find_matches(Cursor::new(&text), &mut result, &pattern, false)?;
        assert_eq!(result, b"Lorem\n");
        Ok(())
    }

    #[test]
    fn find_another_match_inverted() -> Result<(), Box<dyn Error>> {
        let mut result = Vec::new();
        let text = b"Lorem\nIpsum\r\nDOLOR";
        #[allow(
            clippy::trivial_regex,
            reason = "Exercise the Regex-based search API with a literal pattern."
        )]
        let pattern = Regex::new("or")?;

        find_matches(Cursor::new(&text), &mut result, &pattern, true)?;
        assert_eq!(result, b"Ipsum\r\nDOLOR");
        Ok(())
    }

    #[test]
    fn find_math_case_insensitive() -> Result<(), Box<dyn Error>> {
        let mut result = Vec::new();
        let text = b"Lorem\nIpsum\r\nDOLOR";
        #[allow(
            clippy::trivial_regex,
            reason = "Exercise the Regex-based search API with a case-insensitive literal pattern."
        )]
        let pattern = RegexBuilder::new("or").case_insensitive(true).build()?;

        find_matches(Cursor::new(&text), &mut result, &pattern, false)?;
        assert_eq!(result, b"Lorem\nDOLOR");
        Ok(())
    }
}

cli_schema::export_cli!(grep);
