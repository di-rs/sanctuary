use clap::{ArgAction, Parser};
use cli_schema::Schema;
use cli_sysfs::{attribute, names};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'F',
        value_name = "FILE",
        help = "Read a saved lspci hexadecimal configuration dump"
    )]
    dump: Option<PathBuf>,
    #[arg(short = 'i', value_name = "FILE", help = "Read a PCI ID name database")]
    ids: Option<PathBuf>,
    #[arg(short='n',action=ArgAction::Count,help="Print numeric IDs; repeat to include names and IDs")]
    numeric: u8,
    #[arg(short = 'D', help = "Always show the PCI domain")]
    domains: bool,
    #[arg(
        short = 's',
        value_name = "SLOT",
        help = "Select a domain, bus, slot or function"
    )]
    slot: Option<String>,
    #[arg(
        short = 'd',
        value_name = "VENDOR:DEVICE",
        help = "Select vendor and device identifiers in hexadecimal"
    )]
    device: Option<String>,
    #[arg(long, default_value = "/", help = "Read PCI sysfs beneath this root")]
    sysroot: PathBuf,
}
#[derive(Default)]
struct Ids {
    vendor: BTreeMap<u16, String>,
    device: BTreeMap<(u16, u16), String>,
    class: BTreeMap<u16, String>,
}
impl Ids {
    fn read(text: &str) -> Self {
        let mut ids = Self::default();
        let mut vendor = None;
        let mut class = None;
        for line in text
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let (key, label) = line
                .trim()
                .split_once(char::is_whitespace)
                .unwrap_or(("", ""));
            if !line.starts_with('\t') {
                if let Some(c) = line.strip_prefix("C ") {
                    let Some((code, name)) = c.split_once(char::is_whitespace) else {
                        continue;
                    };
                    class = u16::from_str_radix(code, 16).ok();
                    vendor = None;
                    if let Some(n) = class {
                        ids.class.insert(n << 8, name.trim().into());
                    }
                } else {
                    vendor = u16::from_str_radix(key, 16).ok();
                    class = None;
                    if let Some(v) = vendor {
                        ids.vendor.insert(v, label.trim().into());
                    }
                }
            } else if !line.starts_with("\t\t")
                && let Ok(num) = u16::from_str_radix(key, 16)
            {
                if let Some(v) = vendor {
                    ids.device.insert((v, num), label.trim().into());
                }
                if let Some(c) = class {
                    ids.class.insert((c << 8) | num, label.trim().into());
                }
            }
        }
        ids
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Address {
    domain: u16,
    bus: u8,
    slot: u8,
    function: u8,
}
impl Address {
    fn parse(s: &str) -> Option<Self> {
        let (prefix, fun) = s.rsplit_once('.')?;
        let mut words = prefix.rsplit(':');
        let slot = u8::from_str_radix(words.next()?, 16).ok()?;
        let bus = u8::from_str_radix(words.next()?, 16).ok()?;
        let domain = u16::from_str_radix(words.next().unwrap_or("0"), 16).ok()?;
        let function = u8::from_str_radix(fun, 16).ok()?;
        Some(Self {
            domain,
            bus,
            slot,
            function,
        })
    }
    fn label(self, domain: bool) -> String {
        let d = if domain || self.domain != 0 {
            format!("{:04x}:", self.domain)
        } else {
            String::new()
        };
        format!("{d}{:02x}:{:02x}.{:x}", self.bus, self.slot, self.function)
    }
}
struct Device {
    addr: Address,
    vendor: u16,
    id: u16,
    class: u16,
    rev: u8,
}
fn sysfs(root: &Path) -> io::Result<Vec<Device>> {
    let base = root.join("sys/bus/pci/devices");
    let mut devices = Vec::new();
    for name in names(&base)? {
        let Some(addr) = Address::parse(&name) else {
            continue;
        };
        let path = base.join(name);
        let number =
            |attr| u32::from_str_radix(attribute(&path, attr).trim_start_matches("0x"), 16).ok();
        let Some((vendor, id)) = number("vendor").zip(number("device")) else {
            continue;
        };
        devices.push(Device {
            addr,
            vendor: u16::try_from(vendor).map_err(io::Error::other)?,
            id: u16::try_from(id).map_err(io::Error::other)?,
            class: u16::try_from(number("class").unwrap_or_default() >> 8)
                .map_err(io::Error::other)?,
            rev: u8::try_from(number("revision").unwrap_or_default()).map_err(io::Error::other)?,
        });
    }
    Ok(devices)
}
fn dump(path: &Path) -> io::Result<Vec<Device>> {
    let text = fs::read_to_string(path)?;
    let mut devices = Vec::new();
    let mut current = None;
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        if let Some(addr) = Address::parse(key) {
            current = Some(addr);
            continue;
        }
        if key != "00:" {
            continue;
        }
        let Some(addr) = current.take() else { continue };
        let bytes = rest
            .split_ascii_whitespace()
            .take(12)
            .map(|s| u8::from_str_radix(s, 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(io::Error::other)?;
        let [v0, v1, d0, d1, _, _, _, _, rev, _, c0, c1] = bytes.as_slice() else {
            return Err(io::Error::other("incomplete PCI configuration header"));
        };
        devices.push(Device {
            addr,
            vendor: u16::from_le_bytes([*v0, *v1]),
            id: u16::from_le_bytes([*d0, *d1]),
            class: u16::from_le_bytes([*c0, *c1]),
            rev: *rev,
        });
    }
    Ok(devices)
}
fn selector_field(raw: Option<&str>, limit: u16) -> io::Result<Option<u16>> {
    let Some(s) = raw.filter(|s| !s.is_empty() && *s != "*") else {
        return Ok(None);
    };
    let n = u16::from_str_radix(s, 16).map_err(io::Error::other)?;
    if n > limit {
        return Err(io::Error::other("PCI selection is out of range"));
    }
    Ok(Some(n))
}

struct Selector {
    vendor: Option<u16>,
    device: Option<u16>,
    domain: Option<u16>,
    bus: Option<u16>,
    slot: Option<u16>,
    function: Option<u16>,
}

impl Selector {
    fn parse(args: &Args) -> io::Result<Self> {
        let (vendor, device) = if let Some(filter) = &args.device {
            let (vendor, device) = filter
                .split_once(':')
                .filter(|(_, d)| !d.contains(':'))
                .ok_or_else(|| io::Error::other("use vendor:device for ID selection"))?;
            (Some(vendor), Some(device))
        } else {
            (None, None)
        };
        let address = args.slot.as_deref().unwrap_or_default();
        let (prefix, function) = address
            .split_once('.')
            .map_or((address, None), |(p, f)| (p, Some(f)));
        let mut parts = prefix.rsplit(':');
        let slot = parts.next();
        let bus = parts.next();
        let domain = parts.next();
        if parts.next().is_some() {
            return Err(io::Error::other("invalid PCI address selection"));
        }
        Ok(Self {
            vendor: selector_field(vendor, u16::MAX)?,
            device: selector_field(device, u16::MAX)?,
            domain: selector_field(domain, u16::MAX)?,
            bus: selector_field(bus, 255)?,
            slot: selector_field(slot, 31)?,
            function: selector_field(function, 7)?,
        })
    }

    fn matches(&self, d: &Device) -> bool {
        [
            (self.vendor, d.vendor),
            (self.device, d.id),
            (self.domain, d.addr.domain),
            (self.bus, u16::from(d.addr.bus)),
            (self.slot, u16::from(d.addr.slot)),
            (self.function, u16::from(d.addr.function)),
        ]
        .into_iter()
        .all(|(filter, actual)| filter.is_none_or(|value| value == actual))
    }
}
fn describe(device: &Device, ids: &Ids, mode: u8) -> String {
    let class = format!("{:04x}", device.class);
    let pair = format!("{:04x}:{:04x}", device.vendor, device.id);
    if mode == 1 {
        return format!("{class}: {pair}");
    }
    let class_name = ids
        .class
        .get(&device.class)
        .or_else(|| ids.class.get(&(device.class & 0xff00)));
    let vendor = ids.vendor.get(&device.vendor);
    let product = ids.device.get(&(device.vendor, device.id));
    let label = match (vendor, product) {
        (Some(v), Some(p)) => format!("{v} {p}"),
        (Some(v), None) if mode > 1 => format!("{v} Device"),
        (Some(v), None) => format!("{v} Device {:04x}", device.id),
        _ if mode > 1 => "Device".into(),
        _ => format!("Device {pair}"),
    };
    if mode > 1 {
        format!(
            "{} [{class}]: {label} [{pair}]",
            class_name.map_or("Class", String::as_str)
        )
    } else {
        format!(
            "{}: {label}",
            class_name
                .cloned()
                .unwrap_or_else(|| format!("Class {class}"))
        )
    }
}
fn run(args: &Args, out: &mut impl Write) -> io::Result<()> {
    let selector = Selector::parse(args)?;
    let mut devices = match &args.dump {
        Some(path) => dump(path)?,
        None => sysfs(&args.sysroot)?,
    };
    devices.sort_unstable_by_key(|d| d.addr);
    let domains = args.domains || devices.iter().any(|d| d.addr.domain != 0);
    let ids = if args.numeric == 1 {
        Ids::default()
    } else if let Some(path) = &args.ids {
        Ids::read(&fs::read_to_string(path)?)
    } else {
        [
            "/usr/share/misc/pci.ids",
            "/usr/share/hwdata/pci.ids",
            "/usr/share/pci.ids",
        ]
        .iter()
        .find_map(|p| fs::read_to_string(p).ok())
        .map_or_else(Ids::default, |s| Ids::read(&s))
    };
    for d in devices {
        if selector.matches(&d) {
            write!(
                out,
                "{} {}",
                d.addr.label(domains),
                describe(&d, &ids, args.numeric)
            )?;
            if d.rev != 0 {
                write!(out, " (rev {:02x})", d.rev)?;
            }
            out.write_all(b"\n")?;
        }
    }
    Ok(())
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let status = run(&Args::parse(), &mut out);
        out.flush()?;
        Ok(status.map_or_else(
            |e| {
                eprintln!("lspci: {e}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        ))
    })
}
