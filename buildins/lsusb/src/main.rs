use clap::Parser;
use cli_schema::Schema;
use cli_sysfs::{attribute, names};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 's',
        value_name = "[BUS:]DEVICE",
        help = "Select a decimal bus and/or device address"
    )]
    address: Option<String>,
    #[arg(
        short = 'd',
        value_name = "VENDOR:PRODUCT",
        help = "Select hexadecimal vendor or product identifiers"
    )]
    id: Option<String>,
    #[arg(
        long,
        default_value = "/",
        help = "Read USB attributes beneath a Linux filesystem root"
    )]
    sysroot: PathBuf,
}
fn number(text: &str, radix: u32) -> io::Result<Option<u16>> {
    if text.is_empty() {
        Ok(None)
    } else {
        u16::from_str_radix(text, radix)
            .map(Some)
            .map_err(io::Error::other)
    }
}
fn filter(raw: Option<&str>, radix: u32) -> io::Result<(Option<u16>, Option<u16>)> {
    let Some(raw) = raw else {
        return Ok((None, None));
    };
    let (left, right) = match raw.split_once(':') {
        Some(pair) => pair,
        None if radix == 10 => ("", raw),
        None => return Err(io::Error::other("use vendor:product for ID selection")),
    };
    Ok((number(left, radix)?, number(right, radix)?))
}
struct Device {
    bus: u16,
    number: u16,
    vendor: u16,
    product: u16,
    description: String,
}
fn devices(root: &Path) -> io::Result<Vec<Device>> {
    let base = root.join("sys/bus/usb/devices");
    let mut result = Vec::new();
    for name in names(&base)? {
        let path = base.join(name);
        let dec = |k| attribute(&path, k).parse::<u16>().ok();
        let hex = |k| u16::from_str_radix(&attribute(&path, k), 16).ok();
        let Some(((bus, number), (vendor, product))) = dec("busnum")
            .zip(dec("devnum"))
            .zip(hex("idVendor").zip(hex("idProduct")))
        else {
            continue;
        };
        let description = [
            attribute(&path, "manufacturer"),
            attribute(&path, "product"),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
        result.push(Device {
            bus,
            number,
            vendor,
            product,
            description,
        });
    }
    result.sort_unstable_by_key(|d| (std::cmp::Reverse(d.bus), std::cmp::Reverse(d.number)));
    Ok(result)
}
fn run(args: &Args, out: &mut impl Write) -> io::Result<ExitCode> {
    let (bus, number) = filter(args.address.as_deref(), 10)?;
    let (vendor, product) = filter(args.id.as_deref(), 16)?;
    let mut matched = false;
    for d in devices(&args.sysroot)? {
        if [
            (bus, d.bus),
            (number, d.number),
            (vendor, d.vendor),
            (product, d.product),
        ]
        .iter()
        .all(|(wanted, actual)| wanted.is_none_or(|w| w == *actual))
        {
            matched = true;
            writeln!(
                out,
                "Bus {:03} Device {:03}: ID {:04x}:{:04x} {}",
                d.bus, d.number, d.vendor, d.product, d.description
            )?;
        }
    }
    Ok(if matched {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let result = run(&Args::parse(), &mut out).unwrap_or_else(|e| {
            eprintln!("lsusb: {e}");
            ExitCode::FAILURE
        });
        out.flush()?;
        Ok(result)
    })
}
