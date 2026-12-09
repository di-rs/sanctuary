use clap::Parser;
use cli_schema::Schema;
use std::{
    collections::BTreeSet,
    env,
    ffi::{OsStr, OsString},
    io::{self, BufRead, Write},
    os::unix::ffi::OsStrExt,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long,
        help = "List variable names in the supplied format",
        requires = "format"
    )]
    variables: bool,
    #[arg(
        value_name = "SHELL-FORMAT",
        help = "Only substitute variables named in this format"
    )]
    format: Option<OsString>,
}

enum Token<'a> {
    Literal(&'a [u8]),
    Variable(&'a [u8], bool),
}

fn scan(input: impl BufRead, mut emit: impl FnMut(Token) -> io::Result<()>) -> io::Result<()> {
    let mut bytes = input.bytes().peekable();
    let mut name = Vec::new();
    while let Some(byte) = bytes.next() {
        let byte = byte?;
        if byte != b'$' {
            emit(Token::Literal(&[byte]))?;
            continue;
        }
        let braced = bytes.next_if(|b| matches!(b, Ok(b'{'))).is_some();
        let prefix = if braced { &b"${"[..] } else { b"$" };
        if !matches!(bytes.peek(), Some(Ok(b)) if b.is_ascii_alphabetic() || *b == b'_') {
            emit(Token::Literal(prefix))?;
            continue;
        }
        name.clear();
        while let Some(byte) =
            bytes.next_if(|b| matches!(b, Ok(b) if b.is_ascii_alphanumeric() || *b == b'_'))
        {
            name.push(byte?);
        }
        if braced && bytes.next_if(|b| matches!(b, Ok(b'}'))).is_none() {
            emit(Token::Literal(prefix))?;
            emit(Token::Literal(&name))?;
        } else {
            emit(Token::Variable(&name, braced))?;
        }
    }
    Ok(())
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut out = io::BufWriter::new(io::stdout().lock());
        let mut selected = BTreeSet::new();
        if let Some(format) = &args.format {
            scan(format.as_bytes(), |token| {
                if let Token::Variable(name, _) = token {
                    if args.variables {
                        out.write_all(name)?;
                        out.write_all(b"\n")?;
                    } else {
                        selected.insert(name.to_vec());
                    }
                }
                Ok(())
            })?;
        }
        if !args.variables {
            scan(io::stdin().lock(), |token| match token {
                Token::Literal(bytes) => out.write_all(bytes),
                Token::Variable(name, _) if args.format.is_none() || selected.contains(name) => {
                    if let Some(value) = env::var_os(OsStr::from_bytes(name)) {
                        out.write_all(value.as_bytes())?;
                    }
                    Ok(())
                }
                Token::Variable(name, braced) => {
                    out.write_all(if braced { b"${" } else { b"$" })?;
                    out.write_all(name)?;
                    if braced {
                        out.write_all(b"}")?;
                    }
                    Ok(())
                }
            })?;
        }
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
