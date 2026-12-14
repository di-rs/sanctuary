#![deny(clippy::print_stdout, clippy::print_stderr)]

use std::{
    collections::VecDeque,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    str::FromStr,
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum TakeValue {
    PlusZero,
    TakeNum(i64),
}

enum Selection {
    Empty,
    FromStart(u64),
    FromEnd(u64),
}

impl TakeValue {
    const fn selection(self) -> Selection {
        match self {
            Self::PlusZero => Selection::FromStart(0),
            Self::TakeNum(0) => Selection::Empty,
            Self::TakeNum(n) if n > 0 => Selection::FromStart(n.unsigned_abs().saturating_sub(1)),
            Self::TakeNum(n) => Selection::FromEnd(n.unsigned_abs()),
        }
    }
}

impl FromStr for TakeValue {
    type Err = std::num::ParseIntError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == "+0" {
            Ok(Self::PlusZero)
        } else {
            let mut parsed = i64::from_str(s)?;

            if !s.starts_with(['-', '+']) {
                parsed *= -1;
            }

            Ok(Self::TakeNum(parsed))
        }
    }
}

/// # Errors
/// Returns input, seek or output errors.
pub fn print_file_lines(
    mut reader: impl Read + Seek,
    mut writer: impl Write,
    count: TakeValue,
    end: u64,
) -> io::Result<()> {
    let start = reader.stream_position()?;
    if start >= end {
        return Ok(());
    }
    let offset = match count.selection() {
        Selection::Empty => end,
        Selection::FromStart(_) => {
            return print_stream_lines(BufReader::new(reader), writer, count);
        }
        Selection::FromEnd(keep) => suffix_start(&mut reader, start, end, keep)?,
    };
    reader.seek(SeekFrom::Start(offset))?;
    io::copy(&mut reader, &mut writer)?;
    Ok(())
}

fn suffix_start(
    reader: &mut (impl Read + Seek),
    start: u64,
    end: u64,
    mut keep: u64,
) -> io::Result<u64> {
    let mut block = [0u8; 8192];
    let mut offset = end;
    while offset > start {
        let span = offset.saturating_sub(start).min(8192);
        let size = usize::try_from(span).unwrap_or(block.len());
        offset = offset.saturating_sub(span);
        reader.seek(SeekFrom::Start(offset))?;
        let (bytes, _) = block.split_at_mut(size);
        reader.read_exact(bytes)?;
        for (index, &byte) in bytes.iter().enumerate().rev() {
            let next = offset
                .saturating_add(u64::try_from(index).unwrap_or(span))
                .saturating_add(1);
            if byte == b'\n' && next < end {
                keep = keep.saturating_sub(1);
                if keep == 0 {
                    return Ok(next);
                }
            }
        }
    }
    Ok(start)
}

/// # Errors
/// Returns input, seek or output errors.
pub fn print_bytes(
    mut reader: impl Read + Seek,
    mut writer: impl Write,
    count: TakeValue,
    end: u64,
) -> io::Result<()> {
    let start = reader.stream_position()?;
    if start >= end {
        return Ok(());
    }
    let offset = match count.selection() {
        Selection::Empty => end,
        Selection::FromStart(skip) => start.saturating_add(skip).min(end),
        Selection::FromEnd(keep) => end.saturating_sub(keep).max(start),
    };
    reader.seek(SeekFrom::Start(offset))?;
    io::copy(&mut reader, &mut writer)?;
    Ok(())
}

/// Print selected bytes from a non-seekable input, retaining only the tail.
///
/// # Errors
/// Returns input read or output write errors.
pub fn print_stream_bytes(
    reader: impl BufRead,
    writer: impl Write,
    count: TakeValue,
) -> Result<(), std::io::Error> {
    print_stream(reader, writer, count, StreamUnit::Bytes)
}

/// Print selected raw lines from a non-seekable input.
///
/// # Errors
/// Returns input read or output write errors.
pub fn print_stream_lines(
    reader: impl BufRead,
    writer: impl Write,
    count: TakeValue,
) -> Result<(), std::io::Error> {
    print_stream(reader, writer, count, StreamUnit::Lines)
}

#[derive(Clone, Copy)]
enum StreamUnit {
    Bytes,
    Lines,
}

fn print_stream(
    mut reader: impl BufRead,
    mut writer: impl Write,
    count: TakeValue,
    unit: StreamUnit,
) -> io::Result<()> {
    let skip = match count.selection() {
        Selection::Empty => {
            // Zero still consumes a stream through EOF.
            io::copy(&mut reader, &mut io::sink())?;
            return Ok(());
        }
        Selection::FromStart(skip) => skip,
        Selection::FromEnd(keep) => {
            let limit = usize::try_from(keep).unwrap_or(usize::MAX);
            return match unit {
                StreamUnit::Bytes => print_last_bytes(reader, writer, limit),
                StreamUnit::Lines => print_last_lines(reader, writer, limit),
            };
        }
    };
    match unit {
        StreamUnit::Bytes => {
            io::copy(&mut reader.by_ref().take(skip), &mut io::sink())?;
        }
        StreamUnit::Lines => {
            for _ in 0..skip {
                if reader.skip_until(b'\n')? == 0 {
                    return Ok(());
                }
            }
        }
    }
    io::copy(&mut reader, &mut writer)?;
    Ok(())
}

fn print_last_bytes(
    mut reader: impl BufRead,
    mut writer: impl Write,
    limit: usize,
) -> io::Result<()> {
    let mut tail = VecDeque::new();
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            break;
        }
        let len = chunk.len();
        let keep = len.min(limit);
        let discard = tail.len().saturating_sub(limit.saturating_sub(keep));
        tail.drain(..discard);
        tail.extend(chunk.iter().skip(len.saturating_sub(keep)).copied());
        reader.consume(len);
    }
    let (first, second) = tail.as_slices();
    writer.write_all(first)?;
    writer.write_all(second)
}

fn print_last_lines(
    mut reader: impl BufRead,
    mut writer: impl Write,
    limit: usize,
) -> io::Result<()> {
    let mut tail = VecDeque::new();
    loop {
        let mut line = Vec::new();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if tail.len() == limit {
            tail.pop_front();
        }
        tail.push_back(line);
    }
    for line in tail {
        writer.write_all(&line)?;
    }
    Ok(())
}

cli_schema::export_cli!(tail);
