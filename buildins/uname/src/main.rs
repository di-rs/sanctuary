use clap::Parser;
use cli_schema::Schema;
use nix::sys::utsname::uname;
use std::{
    io::{self, Write},
    process::ExitCode,
};

#[expect(
    clippy::struct_excessive_bools,
    reason = "Each field represents a separate command-line switch"
)]
#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, help = "Print all five fields")]
    all: bool,
    #[arg(short = 's', long, help = "Print the kernel name")]
    kernel_name: bool,
    #[arg(short = 'n', long, help = "Print the network node name")]
    nodename: bool,
    #[arg(short = 'r', long, help = "Print the kernel release")]
    kernel_release: bool,
    #[arg(short = 'v', long, help = "Print the kernel version")]
    kernel_version: bool,
    #[arg(short = 'm', long, help = "Print the machine architecture")]
    machine: bool,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let system = uname()?;
        let default =
            !(args.nodename || args.kernel_release || args.kernel_version || args.machine);
        let fields = [
            (args.kernel_name || default, system.sysname()),
            (args.nodename, system.nodename()),
            (args.kernel_release, system.release()),
            (args.kernel_version, system.version()),
            (args.machine, system.machine()),
        ];
        let mut output = io::stdout().lock();
        let mut separator = &b""[..];
        for (_, value) in fields
            .into_iter()
            .filter(|(selected, _)| args.all || *selected)
        {
            output.write_all(separator)?;
            output.write_all(value.as_encoded_bytes())?;
            separator = b" ";
        }
        output.write_all(b"\n")?;
        Ok(ExitCode::SUCCESS)
    })
}
