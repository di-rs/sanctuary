use clap::Parser;
use cli_schema::Schema;
use cli_sysfs::{attribute, names, size};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Block-device selection, units and table output have independent CLI switches"
)]
struct Args {
    #[arg(long, default_value = "/", help = "Read a Linux filesystem snapshot")]
    sysroot: PathBuf,
    #[arg(
        short = 'o',
        long,
        value_delimiter = ',',
        default_value = "NAME,MAJ:MIN,RM,SIZE,RO,TYPE,MOUNTPOINTS",
        help = "Select output columns"
    )]
    output: Vec<String>,
    #[arg(
        short = 'd',
        long,
        help = "Print whole devices without their partitions"
    )]
    nodeps: bool,
    #[arg(short = 'a', long, help = "Include empty and RAM devices")]
    all: bool,
    #[arg(short = 'b', long, help = "Print sizes in bytes")]
    bytes: bool,
    #[arg(short='r',long,conflicts_with_all=["pairs","json"],help="Use unaligned escaped columns")]
    raw: bool,
    #[arg(
        short = 'P',
        long,
        conflicts_with = "json",
        help = "Print KEY=\"value\" pairs"
    )]
    pairs: bool,
    #[arg(short = 'J', long, help = "Write a JSON block device list")]
    json: bool,
    #[arg(short = 'n', long, help = "Omit headings")]
    noheadings: bool,
    #[arg(short = 'l', long, help = "Use a flat device list")]
    list: bool,
    #[arg(short = 'p', long, help = "Use absolute device paths for names")]
    paths: bool,
    #[arg(
        short = 'e',
        long,
        value_delimiter = ',',
        help = "Skip top-level devices with these major numbers"
    )]
    exclude: Vec<u32>,
    #[arg(
        short = 'I',
        long,
        value_delimiter = ',',
        help = "Select top-level devices with these major numbers"
    )]
    include: Vec<u32>,
    #[arg(
        value_name = "DEVICE",
        help = "Limit results to specified devices or partitions"
    )]
    devices: Vec<PathBuf>,
}
struct Device {
    name: String,
    parent: Option<String>,
    last: bool,
    base: PathBuf,
    dev: String,
    sectors: u64,
    kind: String,
    properties: String,
    mounts: Vec<String>,
}
impl Device {
    fn value(&self, field: &str, args: &Args) -> io::Result<String> {
        let device_name = |name: &str| {
            if args.paths {
                format!("/dev/{name}")
            } else {
                name.to_owned()
            }
        };
        let field = match field {
            "NAME" | "KNAME" => device_name(&self.name),
            "PATH" => format!("/dev/{}", self.name),
            "PKNAME" => self.parent.as_deref().map_or_default(device_name),
            "MAJ:MIN" => self.dev.clone(),
            "SIZE" => size(self.sectors.saturating_mul(512), args.bytes),
            "TYPE" => self.kind.clone(),
            "RO" => attribute(&self.base, "ro"),
            "RM" => attribute(&self.base, "removable"),
            "ROTA" => attribute(&self.base, "queue/rotational"),
            "MODEL" => attribute(&self.base, "device/model"),
            "VENDOR" => attribute(&self.base, "device/vendor"),
            "FSTYPE" | "LABEL" | "UUID" => {
                let key = match field {
                    "FSTYPE" => "ID_FS_TYPE=",
                    "LABEL" => "ID_FS_LABEL=",
                    _ => "ID_FS_UUID=",
                };
                self.properties
                    .lines()
                    .find_map(|l| l.trim_start_matches("E:").strip_prefix(key))
                    .unwrap_or_default()
                    .to_owned()
            }
            "MOUNTPOINT" => self.mounts.last().cloned().unwrap_or_default(),
            "MOUNTPOINTS" => self.mounts.join("\n"),
            _ => return Err(io::Error::other(format!("unknown column: {field}"))),
        };
        Ok(field)
    }
}
fn detect_type(name: &str, parent: Option<&str>, base: &Path) -> String {
    if parent.is_some() {
        "part".to_owned()
    } else if name.starts_with("loop") {
        "loop".to_owned()
    } else if name.starts_with("dm-") {
        "dm".to_owned()
    } else if name.starts_with("md") {
        let level = attribute(base, "md/level");
        if level.is_empty() {
            "raid".to_owned()
        } else {
            level
        }
    } else if name.starts_with("sr") {
        "rom".to_owned()
    } else {
        "disk".to_owned()
    }
}
fn mountpoints(root: &Path) -> io::Result<BTreeMap<String, Vec<String>>> {
    let mut mounts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let table = match fs::File::open(root.join("proc/self/mountinfo")) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(mounts),
        Err(error) => return Err(error),
    };
    for mount in cli_mounts::read_mountinfo(io::BufReader::new(table))? {
        if let Some(device) = mount.device_number {
            mounts
                .entry(device)
                .or_default()
                .push(mount.target.to_string_lossy().into_owned());
        }
    }
    Ok(mounts)
}
fn inventory(args: &Args) -> io::Result<Vec<Device>> {
    let block = args.sysroot.join("sys/block");
    let mounts = mountpoints(&args.sysroot)?;
    let wanted: Vec<_> = args.devices.iter().filter_map(|p| p.file_name()).collect();
    let mut seen = Vec::new();
    let mut devices = Vec::new();
    for name in names(&block)? {
        let base = block.join(&name);
        if !base.is_dir() {
            continue;
        }
        let major = attribute(&base, "dev")
            .split(':')
            .next()
            .and_then(|s| s.parse::<u32>().ok());
        if major.is_some_and(|m| {
            args.exclude.contains(&m)
                || !args.include.is_empty() && !args.include.contains(&m)
                || !args.all && m == 1
        }) {
            continue;
        }
        let mut entries = vec![(name.clone(), base.clone(), None)];
        if !args.nodeps || !wanted.is_empty() {
            let mut partitions = Vec::new();
            for child in names(&base)? {
                let path = base.join(&child);
                if let Ok(index) = attribute(&path, "partition").parse::<u32>() {
                    partitions.push((index, child, path));
                }
            }
            partitions.sort_unstable_by_key(|p| p.0);
            entries.extend(
                partitions
                    .into_iter()
                    .map(|(_, child, path)| (child, path, Some(name.clone()))),
            );
        }
        let length = entries.len();
        for (i, (id, path, parent)) in entries.into_iter().enumerate() {
            let exact = wanted.iter().any(|p| *p == std::ffi::OsStr::new(&id));
            if exact {
                seen.push(id.clone());
            }
            if !wanted.is_empty()
                && !exact
                && (args.nodeps || !wanted.iter().any(|p| *p == std::ffi::OsStr::new(&name)))
            {
                continue;
            }
            let sectors = attribute(&path, "size").parse().unwrap_or_default();
            if !args.all && sectors == 0 {
                continue;
            }
            let dev = attribute(&path, "dev");
            let props = fs::read_to_string(args.sysroot.join(format!("run/udev/data/b{dev}")))
                .or_else(|_| {
                    let snapshot_device = args.sysroot.join("dev").join(&id);
                    if args.sysroot != Path::new("/")
                        && fs::symlink_metadata(&snapshot_device)
                            .is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
                    {
                        fs::read_to_string(snapshot_device)
                    } else {
                        Ok(String::new())
                    }
                })
                .unwrap_or_default();
            let kind = detect_type(&id, parent.as_deref(), &path);
            devices.push(Device {
                name: id,
                parent,
                last: i.saturating_add(1) == length,
                base: path,
                properties: props,
                sectors,
                mounts: mounts.get(&dev).cloned().unwrap_or_default(),
                dev,
                kind,
            });
        }
    }
    if let Some(missing) = wanted
        .iter()
        .find(|p| !seen.iter().any(|id| std::ffi::OsStr::new(id) == **p))
    {
        return Err(io::Error::other(format!(
            "{}: not a block device",
            missing.to_string_lossy()
        )));
    }
    Ok(devices)
}
fn escape(s: &str) -> String {
    use std::fmt::Write as _;
    let mut output = String::new();
    for c in s.chars() {
        if c.is_ascii_whitespace() || matches!(c, '"' | '\\') {
            let _ = write!(output, "\\x{:02x}", u32::from(c));
        } else {
            output.push(c);
        }
    }
    output
}
fn run(args: &Args, out: &mut impl Write) -> io::Result<()> {
    let names: Vec<_> = args.output.iter().map(|s| s.to_ascii_uppercase()).collect();
    let entries = inventory(args)?;
    let mut rows = Vec::new();
    for dev in &entries {
        let row = names
            .iter()
            .map(|k| {
                let value = dev.value(k, args)?;
                Ok(if args.raw {
                    escape(&value)
                } else if k == "NAME"
                    && !args.pairs
                    && !args.json
                    && !args.list
                    && dev.parent.is_some()
                {
                    format!("{}{value}", if dev.last { "└─" } else { "├─" })
                } else {
                    value
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        rows.push(row);
    }
    if args.json {
        let mut records: Vec<_> = Vec::new();
        for (row, dev) in rows.iter().zip(&entries) {
            let fields = names
                .iter()
                .zip(row)
                .map(|(k, v)| {
                    let val = match k.as_str() {
                        "RO" | "RM" | "ROTA" => serde_json::Value::Bool(v == "1"),
                        "SIZE" if args.bytes => {
                            v.parse::<u64>().map_or(serde_json::Value::Null, Into::into)
                        }
                        "MOUNTPOINTS" if !v.is_empty() => {
                            serde_json::json!(dev.mounts)
                        }
                        "MOUNTPOINTS" => serde_json::json!([null]),
                        _ if v.is_empty() => serde_json::Value::Null,
                        _ => serde_json::Value::String(v.clone()),
                    };
                    (k.to_ascii_lowercase(), val)
                })
                .collect::<serde_json::Map<_, _>>();
            records.push(fields);
        }
        serde_json::to_writer_pretty(&mut *out, &serde_json::json!({"blockdevices":records}))?;
        out.write_all(b"\n")
    } else if args.pairs {
        for row in &rows {
            let fields: Vec<_> = names
                .iter()
                .zip(row)
                .map(|(k, v)| format!("{k}=\"{}\"", escape(v)))
                .collect();
            writeln!(out, "{}", fields.join(" "))?;
        }
        Ok(())
    } else {
        let right: Vec<_> = names
            .iter()
            .map(|k| matches!(k.as_str(), "MAJ:MIN" | "SIZE" | "RM" | "RO" | "ROTA"))
            .collect();
        cli_sysfs::table(out, &names, &rows, &right, args.raw, !args.noheadings)
    }
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let status = run(&Args::parse(), &mut out);
        out.flush()?;
        Ok(status.map_or_else(
            |e| {
                eprintln!("lsblk: {e}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        ))
    })
}
