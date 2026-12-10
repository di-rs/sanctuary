mod options;

use clap::Parser;
use cli_schema::Schema;
use options::{Options, Status};
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::fd::AsFd,
    os::unix::fs::MetadataExt,
    process::ExitCode,
    time::Instant,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        value_name = "OPERAND",
        help = "Set if, of, bs, ibs, obs, skip, seek, count, conv, iflag or status as NAME=VALUE"
    )]
    operands: Vec<OsString>,
}

fn record(input: &mut File, buf: &mut [u8], full: bool) -> io::Result<usize> {
    let mut used = 0;
    while used < buf.len() {
        match input.read(buf.split_at_mut(used).1) {
            Ok(0) => break,
            Ok(n) => {
                used = used.saturating_add(n);
                if !full {
                    break;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
            Err(e) => return Err(e),
        }
    }
    Ok(used)
}

fn offset(blocks: u64, size: usize) -> io::Result<u64> {
    blocks
        .checked_mul(u64::try_from(size).map_err(io::Error::other)?)
        .ok_or_else(|| io::Error::other("offset exceeds file limits"))
}

fn write_blocks(
    output: &mut File,
    mut input: &[u8],
    size: usize,
    pending: &mut Vec<u8>,
) -> io::Result<()> {
    if !pending.is_empty() {
        let needed = size.saturating_sub(pending.len()).min(input.len());
        let (next, rest) = input.split_at(needed);
        pending.extend_from_slice(next);
        if pending.len() == size {
            output.write_all(pending)?;
            pending.clear();
        }
        input = rest;
    }
    let mut chunks = input.chunks_exact(size);
    for block in &mut chunks {
        output.write_all(block)?;
    }
    pending.extend_from_slice(chunks.remainder());
    Ok(())
}

fn run(options: &Options) -> io::Result<()> {
    let start = Instant::now();
    let mut input = match &options.input {
        Some(path) => File::open(path)?,
        None => File::from(io::stdin().as_fd().try_clone_to_owned()?),
    };
    let mut output = match &options.output {
        Some(path) => OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path)?,
        None => File::from(io::stdout().as_fd().try_clone_to_owned()?),
    };
    let source = input.metadata()?;
    let target = output.metadata()?;
    if source.is_file() && (source.dev(), source.ino()) == (target.dev(), target.ino()) {
        return Err(io::Error::other("input and output are the same file"));
    }
    let seek = offset(options.seek, options.output_block)?;
    if seek > 0 {
        let distance = i64::try_from(seek)
            .map_err(|_| io::Error::other("output offset exceeds file limits"))?;
        output.seek(SeekFrom::Current(distance))?;
    }
    if target.is_file() && options.output.is_some() && !options.conversion.keep {
        output.set_len(seek)?;
    }
    let mut skip = options.skip;
    if skip != 0 && source.is_file() {
        let from = input.stream_position()?;
        let position = from
            .checked_add(offset(skip, options.input_block)?)
            .ok_or_else(|| io::Error::other("input offset exceeds file limits"))?;
        input.seek(SeekFrom::Start(position))?;
        skip = 0;
    }
    let mut buf = Vec::new();
    if skip != 0 || options.count != 0 {
        buf.try_reserve_exact(options.input_block)
            .map_err(io::Error::other)?;
        buf.resize(options.input_block, 0);
    }
    for _ in 0..skip {
        if record(&mut input, &mut buf, options.full)? == 0 {
            break;
        }
    }
    let mut pending = Vec::new();
    let (mut bytes, mut full, mut partial) = (0_u64, 0_u64, 0_u64);
    for _ in 0..options.count {
        let used = record(&mut input, &mut buf, options.full)?;
        if used == 0 {
            break;
        }
        if used == options.input_block {
            full = full.saturating_add(1);
        } else {
            partial = partial.saturating_add(1);
        }
        let written = if options.conversion.pad {
            buf.split_at_mut(used).1.fill(0);
            &buf[..]
        } else {
            buf.split_at(used).0
        };
        if options.direct_blocks {
            output.write_all(written)?;
        } else {
            write_blocks(&mut output, written, options.output_block, &mut pending)?;
        }
        bytes = bytes.saturating_add(u64::try_from(written.len()).map_err(io::Error::other)?);
    }
    output.write_all(&pending)?;
    output.flush()?;
    if options.status != Status::None {
        let (complete, short) = if options.direct_blocks && !options.conversion.pad {
            (full, partial)
        } else {
            let block = u64::try_from(options.output_block).map_err(io::Error::other)?;
            (
                bytes
                    .checked_div(block)
                    .ok_or_else(|| io::Error::other("zero block size"))?,
                u64::from(!bytes.is_multiple_of(block)),
            )
        };
        eprintln!("{full}+{partial} records in\n{complete}+{short} records out");
        if options.status == Status::Transfer {
            let elapsed = start.elapsed().as_secs_f64();
            eprintln!("{bytes} bytes copied, {elapsed:.6} s");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    Args::run(
        || match Options::parse(&Args::parse().operands).and_then(|options| run(&options)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("dd: {error}");
                ExitCode::FAILURE
            }
        },
    )
}
