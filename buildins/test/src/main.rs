use clap::Parser;
use cli_schema::Schema;
use std::{
    cmp::Ordering,
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::{FileTypeExt, MetadataExt},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(about, disable_help_flag = true, disable_version_flag = true)]
struct Args {
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "EXPRESSION"
    )]
    expression: Vec<OsString>,
}

fn unary(operator: &OsStr, value: &OsStr) -> Result<bool, &'static str> {
    let metadata = || fs::metadata(value);
    Ok(match operator.as_encoded_bytes() {
        b"-n" => !value.is_empty(),
        b"-z" => value.is_empty(),
        b"-e" => metadata().is_ok(),
        b"-f" => metadata().is_ok_and(|m| m.is_file()),
        b"-d" => metadata().is_ok_and(|m| m.is_dir()),
        b"-s" => metadata().is_ok_and(|m| m.len() > 0),
        b"-h" | b"-L" => fs::symlink_metadata(value).is_ok_and(|m| m.is_symlink()),
        b"-p" => metadata().is_ok_and(|m| m.file_type().is_fifo()),
        b"-b" => metadata().is_ok_and(|m| m.file_type().is_block_device()),
        b"-c" => metadata().is_ok_and(|m| m.file_type().is_char_device()),
        b"-S" => metadata().is_ok_and(|m| m.file_type().is_socket()),
        _ => return Err("unknown unary operator"),
    })
}

fn decimal(number: &OsStr) -> Result<(bool, &[u8]), &'static str> {
    let word = number.as_encoded_bytes().trim_ascii();
    let digits = word
        .strip_prefix(b"-")
        .or_else(|| word.strip_prefix(b"+"))
        .unwrap_or(word);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err("integer expression expected");
    }
    let digits = digits
        .split_at(digits.iter().take_while(|&&c| c == b'0').count())
        .1;
    Ok((word.starts_with(b"-") && !digits.is_empty(), digits))
}

fn integers(left: &OsStr, right: &OsStr) -> Result<Ordering, &'static str> {
    let (ln, l) = decimal(left)?;
    let (rn, r) = decimal(right)?;
    let magnitude = l.len().cmp(&r.len()).then_with(|| l.cmp(r));
    Ok(rn
        .cmp(&ln)
        .then(if ln { magnitude.reverse() } else { magnitude }))
}

fn binary(left: &OsStr, operator: &OsStr, right: &OsStr) -> Option<Result<bool, &'static str>> {
    let op = operator.as_encoded_bytes();
    Some(Ok(match op {
        b"=" | b"==" => left == right,
        b"!=" => left != right,
        b"<" => left < right,
        b">" => left > right,
        b"-ef" => fs::metadata(left)
            .ok()
            .zip(fs::metadata(right).ok())
            .is_some_and(|(a, b)| (a.dev(), a.ino()) == (b.dev(), b.ino())),
        b"-eq" | b"-ne" | b"-lt" | b"-le" | b"-gt" | b"-ge" => {
            return Some(integers(left, right).map(|order| match op {
                b"-eq" => order.is_eq(),
                b"-ne" => order.is_ne(),
                b"-lt" => order.is_lt(),
                b"-le" => order.is_le(),
                b"-gt" => order.is_gt(),
                _ => order.is_ge(),
            }));
        }
        _ => return None,
    }))
}

fn evaluate(mut words: &[OsString]) -> Result<bool, &'static str> {
    let mut negate = false;
    loop {
        let result = match words {
            [] => false,
            [value] => !value.is_empty(),
            [left, op, right] if let Some(result) = binary(left, op, right) => result?,
            [bang, rest @ ..] if bang == "!" => {
                negate = !negate;
                words = rest;
                continue;
            }
            [open, rest @ .., close] if !rest.is_empty() && open == "(" && close == ")" => {
                words = rest;
                continue;
            }
            [open, close] if open == "(" && close == ")" => return Err("invalid expression"),
            [op, value] => unary(op, value)?,
            _ => return Err("invalid expression"),
        };
        return Ok(result != negate);
    }
}

fn main() -> ExitCode {
    Args::run(
        || match evaluate(&std::env::args_os().skip(1).collect::<Vec<_>>()) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(message) => {
                eprintln!("test: {message}");
                ExitCode::from(2)
            }
        },
    )
}
