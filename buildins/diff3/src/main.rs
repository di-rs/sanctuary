mod blocks;

use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read, Write},
    ops::Range,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'm',
        long,
        help = "Write a merged file, marking conflicts and returning status 1 for conflicts"
    )]
    merge: bool,
    #[arg(
        short = 'E',
        long = "show-overlap",
        requires = "merge",
        conflicts_with = "show_all",
        help = "Mark conflicts without showing their ancestor"
    )]
    show_overlap: bool,
    #[arg(
        short = 'A',
        long,
        requires = "merge",
        help = "Use three-way conflict markers (default for -m)"
    )]
    show_all: bool,
    #[arg(
        short = 'L',
        long = "label",
        value_name = "LABEL",
        help = "Name each file in conflict markers in argument order"
    )]
    labels: Vec<OsString>,
    #[arg(
        value_name = "MINE",
        help = "Locally edited file, or - for standard input"
    )]
    mine: PathBuf,
    #[arg(value_name = "OLDER", help = "Common ancestor")]
    base: PathBuf,
    #[arg(value_name = "YOURS", help = "Other edited version")]
    yours: PathBuf,
}

type Lines<'a> = &'a [&'a [u8]];

fn dump(out: &mut impl Write, lines: Lines<'_>) -> io::Result<()> {
    for line in lines {
        out.write_all(line)?;
    }
    Ok(())
}

fn marker(out: &mut impl Write, text: &[u8], label: &OsStr) -> io::Result<()> {
    out.write_all(text)?;
    out.write_all(label.as_bytes())?;
    out.write_all(b"\n")
}

fn report_file(
    out: &mut impl Write,
    number: u8,
    range: &Range<usize>,
    lines: Lines<'_>,
    show: bool,
) -> io::Result<()> {
    match range.len() {
        0 => writeln!(out, "{number}:{}a", range.start)?,
        1 => writeln!(out, "{number}:{}c", range.end)?,
        _ => writeln!(
            out,
            "{number}:{},{}c",
            range.start.saturating_add(1),
            range.end
        )?,
    }
    if show {
        for line in lines {
            out.write_all(b"  ")?;
            out.write_all(line)?;
        }
    }
    Ok(())
}

fn report(
    out: &mut impl Write,
    block: &blocks::Block,
    mine: Lines<'_>,
    base: Lines<'_>,
    yours: Lines<'_>,
) -> io::Result<()> {
    let odd = if mine == base {
        "3"
    } else if mine == yours {
        "2"
    } else if base == yours {
        "1"
    } else {
        ""
    };
    writeln!(out, "===={odd}")?;
    report_file(out, 1, &block.mine, mine, odd != "2" && odd != "3")?;
    if odd == "2" {
        report_file(out, 3, &block.yours, yours, true)?;
        report_file(out, 2, &block.base, base, true)?;
    } else {
        report_file(out, 2, &block.base, base, odd != "1")?;
        report_file(out, 3, &block.yours, yours, true)?;
    }
    Ok(())
}

fn merge(
    out: &mut impl Write,
    args: &Args,
    mine: Lines<'_>,
    base: Lines<'_>,
    yours: Lines<'_>,
) -> io::Result<bool> {
    if mine == base {
        dump(out, yours)?;
        return Ok(false);
    }
    if base == yours || (args.show_overlap && mine == yours) {
        dump(out, mine)?;
        return Ok(false);
    }
    let label = |index: usize| -> &OsStr {
        args.labels.get(index).map_or_else(
            || match index {
                0 => args.mine.as_os_str(),
                1 => args.base.as_os_str(),
                _ => args.yours.as_os_str(),
            },
            OsString::as_os_str,
        )
    };
    if mine == yours {
        marker(out, b"<<<<<<< ", label(1))?;
        dump(out, base)?;
    } else {
        marker(out, b"<<<<<<< ", label(0))?;
        dump(out, mine)?;
        if !args.show_overlap {
            marker(out, b"||||||| ", label(1))?;
            dump(out, base)?;
        }
    }
    out.write_all(b"=======\n")?;
    dump(out, yours)?;
    marker(out, b">>>>>>> ", label(2))?;
    Ok(true)
}

fn lines(data: &[u8]) -> Vec<&[u8]> {
    data.split_inclusive(|b| *b == b'\n').collect()
}

impl Args {
    fn compare(&self) -> io::Result<bool> {
        if self.labels.len() > 3 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "at most three labels are allowed",
            ));
        }
        let mut stdin_used = false;
        let mut read = |path: &Path| -> io::Result<Vec<u8>> {
            if path != Path::new("-") {
                return fs::read(path);
            }
            if stdin_used {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "only one input may be stdin",
                ));
            }
            stdin_used = true;
            let mut text = Vec::new();
            io::stdin().lock().read_to_end(&mut text)?;
            Ok(text)
        };
        let [local, older, other] = [read(&self.mine)?, read(&self.base)?, read(&self.yours)?];
        let mine = lines(&local);
        let base = lines(&older);
        let yours = lines(&other);
        let mut conflicts = false;
        let mut cursor = 0;
        let mut out = io::BufWriter::new(io::stdout().lock());
        for block in blocks::blocks(&mine, &base, &yours) {
            let a = mine
                .get(block.mine.clone())
                .ok_or_else(|| io::Error::other("invalid local span"))?;
            let b = base
                .get(block.base.clone())
                .ok_or_else(|| io::Error::other("invalid ancestor span"))?;
            let c = yours
                .get(block.yours.clone())
                .ok_or_else(|| io::Error::other("invalid remote span"))?;
            if self.merge {
                dump(
                    &mut out,
                    mine.get(cursor..block.mine.start)
                        .ok_or_else(|| io::Error::other("overlapping local spans"))?,
                )?;
                conflicts |= merge(&mut out, self, a, b, c)?;
            } else {
                report(&mut out, &block, a, b, c)?;
            }
            cursor = block.mine.end;
        }
        if self.merge {
            dump(&mut out, mine.get(cursor..).unwrap_or_default())?;
        }
        out.flush()?;
        Ok(conflicts)
    }
}

fn main() -> ExitCode {
    Args::run(|| match Args::parse().compare() {
        Ok(conflicts) => ExitCode::from(u8::from(conflicts)),
        Err(err) => {
            eprintln!("diff3: {err}");
            ExitCode::from(2)
        }
    })
}
