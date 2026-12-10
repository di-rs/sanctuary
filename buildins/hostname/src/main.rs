use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, help = "Print the name up to the first dot")]
    short: bool,
}

fn short_name(name: &[u8]) -> &[u8] {
    name.split(|&b| b == b'.').next().unwrap_or_default()
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let hostname = nix::unistd::gethostname()?;
        let name = hostname.as_encoded_bytes();
        let value = if args.short { short_name(name) } else { name };
        let mut output = io::stdout().lock();
        output.write_all(value)?;
        output.write_all(b"\n")?;
        Ok(ExitCode::SUCCESS)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn short_query_keeps_bytes_through_the_first_label() {
        assert_eq!(super::short_name(b"host\xff.zone.example"), b"host\xff");
        assert_eq!(super::short_name(b"single"), b"single");
    }
}
