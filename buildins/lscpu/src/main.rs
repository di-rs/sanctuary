use clap::Parser;
use cli_schema::Schema;
use cli_sysfs::{attribute, names};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "CPU visibility and report format switches are independent command arguments"
)]
struct Args {
    #[arg(
        short = 's',
        long,
        default_value = "/",
        help = "Read a captured Linux filesystem root"
    )]
    sysroot: PathBuf,
    #[arg(short='p',long,num_args=0..=1,require_equals=true,default_missing_value="CPU,CORE,SOCKET,NODE", help="Print comma-separated CPU records with optional columns")]
    parse: Option<String>,
    #[arg(short='e',long,num_args=0..=1,require_equals=true,default_missing_value="CPU,CORE,SOCKET,NODE,ONLINE",conflicts_with="parse",help="Print a CPU table with optional columns")]
    extended: Option<String>,
    #[arg(short='a',long,conflicts_with_all=["online","offline"],help="Include online and offline processors")]
    all: bool,
    #[arg(
        short = 'b',
        long,
        conflicts_with = "offline",
        help = "Select online processors"
    )]
    online: bool,
    #[arg(short = 'c', long, help = "Select offline processors")]
    offline: bool,
    #[arg(short = 'y', long, help = "Show hardware core and socket IDs")]
    physical: bool,
    #[arg(
        short = 'J',
        long,
        conflicts_with = "parse",
        help = "Write a JSON report"
    )]
    json: bool,
}

struct Cpu {
    id: u32,
    core: Option<u32>,
    socket: Option<u32>,
    node: Option<u32>,
    online: bool,
}
fn membership(list: &str, id: u32) -> bool {
    list.split(',').any(|part| {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        a.parse::<u32>()
            .ok()
            .zip(b.parse::<u32>().ok())
            .is_some_and(|(low, high)| (low..=high).contains(&id))
    })
}
fn inventory(root: &Path) -> io::Result<Vec<Cpu>> {
    let system = root.join("sys/devices/system/cpu");
    let online = attribute(&system, "online");
    let mut cpus = Vec::new();
    for name in names(&system)? {
        let Some(id) = name.strip_prefix("cpu").and_then(|n| n.parse().ok()) else {
            continue;
        };
        let path = system.join(name);
        let node = names(&path)?
            .iter()
            .find_map(|n| n.strip_prefix("node")?.parse().ok());
        let topology = path.join("topology");
        cpus.push(Cpu {
            id,
            core: attribute(&topology, "core_id").parse().ok(),
            socket: attribute(&topology, "physical_package_id").parse().ok(),
            node,
            online: if online.is_empty() {
                attribute(&path, "online") != "0"
            } else {
                membership(&online, id)
            },
        });
    }
    cpus.sort_unstable_by_key(|c| c.id);
    Ok(cpus)
}
fn field(cpu: &Cpu, field: &str, parse: bool) -> io::Result<String> {
    let value = match field {
        "CPU" => Some(cpu.id),
        "CORE" => cpu.core,
        "SOCKET" => cpu.socket,
        "NODE" => cpu.node,
        "ONLINE" => {
            return Ok(match (parse, cpu.online) {
                (true, true) => "Y",
                (true, false) => "N",
                (false, true) => "yes",
                (false, false) => "no",
            }
            .to_owned());
        }
        _ => return Err(io::Error::other(format!("unknown column: {field}"))),
    };
    Ok(value.map_or_else(
        || if parse { String::new() } else { "-".to_owned() },
        |n| n.to_string(),
    ))
}
fn remap(cpus: &mut [Cpu]) {
    let sockets: Vec<_> = cpus
        .iter()
        .filter_map(|c| c.socket)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let cores: Vec<_> = cpus
        .iter()
        .filter_map(|c| c.socket.zip(c.core))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    for cpu in cpus {
        cpu.core = cpu
            .socket
            .zip(cpu.core)
            .and_then(|c| cores.binary_search(&c).ok())
            .and_then(|v| v.try_into().ok());
        cpu.socket = cpu
            .socket
            .and_then(|s| sockets.binary_search(&s).ok())
            .and_then(|v| v.try_into().ok());
    }
}
fn summary(root: &Path, cpus: &[Cpu]) -> Vec<(String, String)> {
    let count = |f: fn(&Cpu) -> Option<u32>| {
        cpus.iter()
            .filter_map(f)
            .collect::<BTreeSet<_>>()
            .len()
            .to_string()
    };
    let mut items = vec![
        ("CPU(s):".to_owned(), cpus.len().to_string()),
        (
            "On-line CPU(s) list:".into(),
            attribute(&root.join("sys/devices/system/cpu"), "online"),
        ),
        ("Socket(s):".into(), count(|c| c.socket)),
    ];
    if let Ok(text) = fs::read_to_string(root.join("proc/cpuinfo")) {
        for (label, key) in [
            ("Vendor ID:", "vendor_id"),
            ("Model name:", "model name"),
            ("Flags:", "flags"),
        ] {
            if let Some(value) = text
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find_map(|(k, v)| (k.trim() == key).then(|| v.trim().to_owned()))
            {
                items.push((label.to_owned(), value));
            }
        }
    }
    items
}
fn run(args: &Args, out: &mut impl Write) -> io::Result<()> {
    let mut cpus = inventory(&args.sysroot)?;
    let Some(selection) = args.parse.as_ref().or(args.extended.as_ref()) else {
        let items = summary(&args.sysroot, &cpus);
        if args.json {
            let rows: Vec<_> = items
                .into_iter()
                .map(|(field, data)| serde_json::json!({"field":field,"data":data}))
                .collect();
            serde_json::to_writer_pretty(&mut *out, &serde_json::json!({"lscpu":rows}))?;
            return out.write_all(b"\n");
        }
        for (k, v) in items {
            writeln!(out, "{k:<22} {v}")?;
        }
        return Ok(());
    };
    let columns: Vec<_> = selection.split(',').map(str::to_ascii_uppercase).collect();
    if !args.physical {
        remap(&mut cpus);
    }
    let parse = args.parse.is_some();
    let mut rows = Vec::new();
    for cpu in &cpus {
        if args.offline && cpu.online
            || !cpu.online && !args.offline && (args.online || parse && !args.all)
        {
            continue;
        }
        rows.push(
            columns
                .iter()
                .map(|c| field(cpu, c, parse))
                .collect::<io::Result<Vec<_>>>()?,
        );
    }
    if parse {
        out.write_all(b"# The following is the parsable format, which can be fed to other\n# programs. Each different item in every column has an unique ID\n# starting usually from zero.\n")?;
        let names: Vec<_> = columns
            .iter()
            .map(|c| match c.as_str() {
                "CORE" => "Core",
                "SOCKET" => "Socket",
                "ONLINE" => "Online",
                "NODE" => "Node",
                s => s,
            })
            .collect();
        writeln!(out, "# {}", names.join(","))?;
        for row in rows {
            writeln!(out, "{}", row.join(","))?;
        }
    } else if args.json {
        let records: Vec<_> = rows
            .iter()
            .map(|r| {
                columns
                    .iter()
                    .zip(r)
                    .map(|(k, v)| {
                        let val = if k == "ONLINE" {
                            serde_json::Value::Bool(v == "yes")
                        } else {
                            v.parse::<u32>().map_or(serde_json::Value::Null, Into::into)
                        };
                        (k.to_ascii_lowercase(), val)
                    })
                    .collect::<serde_json::Map<_, _>>()
            })
            .collect();
        serde_json::to_writer_pretty(&mut *out, &serde_json::json!({"cpus":records}))?;
        out.write_all(b"\n")?;
    } else {
        cli_sysfs::table(
            out,
            &columns,
            &rows,
            &vec![true; columns.len()],
            false,
            true,
        )?;
    }
    Ok(())
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let res = run(&Args::parse(), &mut out);
        out.flush()?;
        Ok(res.map_or_else(
            |e| {
                eprintln!("lscpu: {e}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        ))
    })
}
