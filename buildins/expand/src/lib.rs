use std::{
    fs::File,
    io::{self, BufRead, BufReader, Write},
    num::NonZeroUsize,
    path::{Path, PathBuf},
    process::ExitCode,
    str::FromStr,
};

#[derive(Clone, Debug)]
pub struct TabStops {
    positions: Vec<usize>,
    repeat: Option<NonZeroUsize>,
    offset: usize,
}

impl FromStr for TabStops {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut positions = Vec::new();
        let mut repeat = None;
        let mut offset = 0;
        for field in value.split([',', ' ', '\t']).filter(|p| !p.is_empty()) {
            if repeat.is_some() {
                return Err("a repeating interval must come last");
            }
            let distance = field.trim_start_matches(['+', '/']);
            let count = distance
                .parse::<NonZeroUsize>()
                .map_err(|_| "expected positive tab positions")?;
            if distance == field {
                if positions.last().is_some_and(|last| count.get() <= *last) {
                    return Err("tab positions must increase");
                }
                positions.push(count.get());
            } else {
                if field.len().saturating_sub(distance.len()) != 1 {
                    return Err("invalid repeating tab interval");
                }
                if field.starts_with('+') {
                    offset = positions.last().copied().unwrap_or_default();
                }
                repeat = Some(count);
            }
        }
        if positions.is_empty() && repeat.is_none() {
            return Err("expected at least one tab position");
        }
        if positions.len() == 1 && repeat.is_none() {
            repeat = positions.pop().and_then(NonZeroUsize::new);
        }
        Ok(Self {
            positions,
            repeat,
            offset,
        })
    }
}

impl Default for TabStops {
    fn default() -> Self {
        Self {
            positions: Vec::new(),
            repeat: NonZeroUsize::new(8),
            offset: 0,
        }
    }
}

impl TabStops {
    #[must_use]
    pub fn next(&self, column: usize) -> Option<usize> {
        let index = self.positions.partition_point(|&p| p <= column);
        if let Some(&next) = self.positions.get(index) {
            return Some(next);
        }
        let step = self.repeat?;
        let within = column.saturating_sub(self.offset) % step;
        column.checked_add(step.get().saturating_sub(within))
    }
}

/// # Errors
/// Returns the first output error.
pub fn spaces(out: &mut dyn Write, mut count: usize) -> io::Result<()> {
    const BLOCK: [u8; 128] = [b' '; 128];
    while count > 0 {
        let chunk = BLOCK.get(..count).unwrap_or(&BLOCK);
        out.write_all(chunk)?;
        count = count.saturating_sub(chunk.len());
    }
    Ok(())
}

pub fn filter_files(
    name: &str,
    files: &[PathBuf],
    mut transform: impl FnMut(&[u8], &mut dyn Write) -> io::Result<()>,
) -> ExitCode {
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut failed = false;
    let mut run = || -> io::Result<()> {
        let stdin = io::stdin();
        let operands = files
            .iter()
            .map(PathBuf::as_path)
            .chain(files.is_empty().then_some(Path::new("-")));
        for path in operands {
            let input: io::Result<Box<dyn BufRead>> = if path == Path::new("-") {
                Ok(Box::new(stdin.lock()))
            } else {
                File::open(path).map(|f| -> Box<dyn BufRead> { Box::new(BufReader::new(f)) })
            };
            let mut reader = match input {
                Ok(reader) => reader,
                Err(err) => {
                    eprintln!("{name}: {}: {err}", path.display());
                    failed = true;
                    continue;
                }
            };
            loop {
                match reader.fill_buf() {
                    Ok([]) => break,
                    Ok(buf) => {
                        transform(buf, &mut output)?;
                        let len = buf.len();
                        reader.consume(len);
                    }
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                    Err(err) => {
                        eprintln!("{name}: {}: {err}", path.display());
                        failed = true;
                        break;
                    }
                }
            }
        }
        transform(&[], &mut output)?;
        output.flush()
    };
    match run() {
        Ok(()) => ExitCode::from(u8::from(failed)),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => ExitCode::from(141),
        Err(err) => {
            eprintln!("{name}: {err}");
            ExitCode::FAILURE
        }
    }
}

cli_schema::export_cli!(cli_tabs);
