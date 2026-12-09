use clap::Parser;
use cli_compression::Options;
use cli_schema::Schema;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    process::ExitCode,
};
use zstd_safe::{CCtx, CParameter, DCtx, InBuffer, OutBuffer, SafeResult};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    options: Options,
}

enum Codec {
    Compress(CCtx<'static>),
    Decompress(DCtx<'static>),
}

fn checked(result: SafeResult) -> io::Result<usize> {
    result
        .map_err(|code| io::Error::new(io::ErrorKind::InvalidData, zstd_safe::get_error_name(code)))
}

fn transform(input: &mut dyn Read, output: &mut dyn Write, decode: bool) -> io::Result<()> {
    let mut codec = if decode {
        let mut ctx = DCtx::create();
        checked(ctx.init())?;
        Codec::Decompress(ctx)
    } else {
        let mut ctx = CCtx::create();
        checked(ctx.init(0))?;
        checked(ctx.set_parameter(CParameter::ChecksumFlag(true)))?;
        Codec::Compress(ctx)
    };
    let mut input = BufReader::with_capacity(128 * 1024, input);
    let mut bytes = Vec::with_capacity(128 * 1024);
    let mut frame_complete = false;
    loop {
        let chunk = input.fill_buf()?;
        let finished = chunk.is_empty();
        if decode && finished && frame_complete {
            return Ok(());
        }
        bytes.clear();
        let mut src = InBuffer::around(chunk);
        let mut dst = OutBuffer::around(&mut bytes);
        let remaining = match &mut codec {
            Codec::Compress(ctx) if finished => checked(ctx.end_stream(&mut dst))?,
            Codec::Compress(ctx) => checked(ctx.compress_stream(&mut dst, &mut src))?,
            Codec::Decompress(ctx) => checked(ctx.decompress_stream(&mut dst, &mut src))?,
        };
        let consumed = src.pos();
        output.write_all(&bytes)?;
        input.consume(consumed);
        if finished && remaining == 0 {
            return Ok(());
        }
        if finished && bytes.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated Zstandard frame",
            ));
        }
        frame_complete = remaining == 0;
    }
}

fn main() -> ExitCode {
    Args::run(|| cli_compression::run("zstd", ".zst", true, &Args::parse().options, transform))
}
