use clap::Parser;
use cli_schema::Schema;
use std::{collections::BTreeMap, fs, io, path::Path, process::ExitCode};

const TYPES: [&str; 8] = ["mnt", "net", "ipc", "user", "pid", "uts", "cgroup", "time"];

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'o',
        long,
        value_delimiter = ',',
        default_value = "NS,TYPE,NPROCS,PID,USER,COMMAND",
        help = "Select output columns"
    )]
    output: Vec<String>,
    #[arg(short = 'n', long, help = "Omit column headings")]
    noheadings: bool,
    #[arg(short = 'r', long, help = "Write unaligned rows")]
    raw: bool,
    #[arg(
        short = 'p',
        long = "task",
        value_name = "PID",
        help = "List namespaces containing PID"
    )]
    task: Option<u32>,
    #[arg(short='t',long="type",value_parser=TYPES,help="Limit namespace types")]
    types: Vec<String>,
    #[arg(
        value_name = "NAMESPACE",
        help = "Restrict output to one namespace inode"
    )]
    namespace: Option<u64>,
}

struct Namespace<'a> {
    kind: &'a str,
    id: u64,
    first: &'a cli_proc::Process,
    uid: u32,
    count: usize,
    includes_task: bool,
}

fn collect<'a>(
    processes: &'a [cli_proc::Process],
    root: &Path,
    args: &Args,
) -> BTreeMap<(u64, &'a str), Namespace<'a>> {
    let mut found = BTreeMap::new();
    for proc in processes {
        let path = root.join("proc").join(proc.pid.to_string());
        let uid = fs::read_to_string(path.join("status"))
            .ok()
            .and_then(|s| {
                s.lines()
                    .find_map(|line| line.strip_prefix("Uid:"))
                    .and_then(|v| v.split_ascii_whitespace().next())
                    .and_then(|s| s.parse().ok())
            })
            .unwrap_or_default();
        for kind in TYPES {
            if !args.types.is_empty() && !args.types.iter().any(|s| s == kind) {
                continue;
            }
            let Ok(target) = fs::read_link(path.join("ns").join(kind)) else {
                continue;
            };
            let Some(id) = target
                .to_str()
                .and_then(|s| s.strip_suffix(']'))
                .and_then(|s| s.split_once(":["))
                .and_then(|(k, i)| (k == kind).then_some(i))
                .and_then(|s| s.parse::<u64>().ok())
            else {
                continue;
            };
            if args.namespace.is_some_and(|n| n != id) {
                continue;
            }
            let entry = found.entry((id, kind)).or_insert(Namespace {
                kind,
                id,
                first: proc,
                uid,
                count: 0,
                includes_task: false,
            });
            entry.count = entry.count.saturating_add(1);
            entry.includes_task |= args.task.is_none_or(|p| p == proc.pid);
        }
    }
    found
}
fn cell(column: &str, ns: &Namespace<'_>, users: &BTreeMap<u32, String>) -> String {
    let proc = ns.first;
    match column {
        "NS" => ns.id.to_string(),
        "TYPE" => ns.kind.into(),
        "NPROCS" => ns.count.to_string(),
        "PID" => proc.pid.to_string(),
        "PPID" => proc.parent.to_string(),
        "UID" => ns.uid.to_string(),
        "USER" => users
            .get(&ns.uid)
            .cloned()
            .unwrap_or_else(|| ns.uid.to_string()),
        "PATH" => format!("/proc/{}/ns/{}", proc.pid, ns.kind),
        "COMMAND" => {
            if proc.arguments.is_empty() {
                format!("[{}]", proc.name.to_string_lossy())
            } else {
                proc.arguments
                    .iter()
                    .map(|s| s.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        }
        _ => String::new(),
    }
}
fn run(args: &Args) -> io::Result<()> {
    let root = cli_proc::root();
    let processes = cli_proc::processes(&root)?;
    let namespaces = collect(&processes, &root, args);
    let names = fs::read_to_string(root.join("etc/passwd")).unwrap_or_default();
    let users = names
        .lines()
        .filter_map(|row| {
            let mut fields = row.split(':');
            let name = fields.next()?;
            let uid = fields.nth(1)?.parse().ok()?;
            Some((uid, String::from(name)))
        })
        .collect();
    let columns = args
        .output
        .iter()
        .map(|s| s.to_ascii_uppercase())
        .collect::<Vec<_>>();
    if columns.iter().any(|s| {
        !matches!(
            s.as_str(),
            "NS" | "TYPE" | "NPROCS" | "PID" | "PPID" | "COMMAND" | "UID" | "USER" | "PATH"
        )
    }) {
        return Err(io::Error::other("unknown output column"));
    }
    let numbers = columns
        .iter()
        .map(|s| matches!(s.as_str(), "NS" | "NPROCS" | "PID" | "PPID" | "UID"))
        .collect::<Vec<_>>();
    let rows = namespaces
        .values()
        .filter(|n| n.includes_task)
        .map(|ns| columns.iter().map(|c| cell(c, ns, &users)).collect())
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return Ok(());
    }
    cli_sysfs::table(
        &mut io::stdout().lock(),
        &columns,
        &rows,
        &numbers,
        args.raw,
        !args.noheadings,
    )
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| ExitCode::SUCCESS))
}
