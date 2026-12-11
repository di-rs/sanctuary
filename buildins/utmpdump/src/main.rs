use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    net::{Ipv4Addr, Ipv6Addr},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        value_name = "FILE",
        help = "Read a utmp or wtmp file; default to standard input"
    )]
    file: Option<PathBuf>,
}
fn row(r: &cli_utmp::Record<'_>, out: &mut impl Write) -> io::Result<()> {
    let address = if let [a, b, c, d, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] = r.address {
        Ipv4Addr::new(a, b, c, d).to_string()
    } else {
        Ipv6Addr::from(r.address).to_string()
    };
    let time = chrono::DateTime::from_timestamp(
        r.timestamp,
        u32::try_from(r.microseconds)
            .unwrap_or_default()
            .saturating_mul(1000),
    )
    .map_or_else(String::new, |d| {
        d.format("%Y-%m-%dT%H:%M:%S,%6f%:z").to_string()
    });
    write!(out, "[{}] [{:05}] ", r.kind, r.pid)?;
    for (field, width) in [(r.id, 4), (r.user, 8), (r.terminal, 12), (r.host, 20)] {
        let value = String::from_utf8_lossy(field);
        write!(out, "[{value:<width$}] ")?;
    }
    writeln!(out, "[{address:<15}] [{time}]")
}
fn run(args: &Args, out: &mut impl Write) -> io::Result<()> {
    if let Some(path) = &args.file {
        let file = std::fs::File::open(path)?;
        let length = file.metadata()?.len();
        eprintln!("Utmp dump of {}", path.display());
        cli_utmp::read_records(io::BufReader::new(file), length, |r| row(&r, out))
    } else {
        eprintln!("Utmp dump of stdin");
        cli_utmp::read_records(io::stdin().lock(), 0, |r| row(&r, out))
    }
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let status = run(&Args::parse(), &mut out);
        out.flush()?;
        Ok(status.map_or_else(
            |e| {
                eprintln!("utmpdump: {e}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        ))
    })
}
