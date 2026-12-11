use clap::Parser;
use cli_schema::Schema;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    display: Display,
    #[arg(short = 'p', long = "show-pids", help = "Include process IDs")]
    pids: bool,
    #[arg(short = 'n', long = "numeric-sort", help = "Sort siblings by PID")]
    numeric: bool,
    #[arg(short = 'T', long, help = "Omit process threads")]
    hide_threads: bool,
    #[arg(
        value_name = "PID",
        default_value_t = 1,
        help = "Start at this process"
    )]
    pid: u32,
}
#[derive(clap::Args)]
struct LineDrawing {
    #[arg(
        short = 'A',
        long,
        conflicts_with = "unicode",
        help = "Draw an ASCII tree"
    )]
    ascii: bool,
    #[arg(short = 'U', long, help = "Draw a Unicode tree")]
    unicode: bool,
}
#[derive(clap::Args)]
struct Display {
    #[command(flatten)]
    drawing: LineDrawing,
    #[arg(
        short = 'c',
        long = "compact-not",
        help = "Display identical subtrees individually"
    )]
    compact_not: bool,
    #[arg(short = 'l', long, help = "Keep complete lines")]
    long: bool,
}
struct Node {
    name: String,
    children: Vec<u32>,
}
struct Glyphs {
    single: &'static str,
    first: &'static str,
    more: &'static str,
    last: &'static str,
    bar: &'static str,
}
fn render(name: &str, children: Vec<Vec<String>>, g: &Glyphs, compact: bool) -> Vec<String> {
    let mut groups: Vec<(usize, Vec<String>)> = Vec::new();
    for subtree in children {
        if compact && let Some((n, _)) = groups.iter_mut().find(|(_, old)| *old == subtree) {
            *n = n.saturating_add(1);
        } else {
            groups.push((1, subtree));
        }
    }
    if groups.is_empty() {
        return vec![String::from(name)];
    }
    let width = name.chars().count();
    let last = groups.len().saturating_sub(1);
    let indent = " ".repeat(width.saturating_add(1));
    let mut rows = Vec::new();
    for (i, (count, mut child)) in groups.into_iter().enumerate() {
        if count > 1 {
            let label = format!("{count}*[");
            if let Some(first) = child.first_mut() {
                first.insert_str(0, &label);
            }
            for line in child.iter_mut().skip(1) {
                line.insert_str(0, &" ".repeat(label.len()));
            }
            if let Some(end) = child.last_mut() {
                end.push(']');
            }
        }
        let mut lines = child.into_iter();
        let Some(head) = lines.next() else {
            continue;
        };
        if i == 0 {
            rows.push(format!(
                "{name}{}{head}",
                if last == 0 { g.single } else { g.first }
            ));
        } else {
            rows.push(format!(
                "{indent}{}{head}",
                if i == last { g.last } else { g.more }
            ));
        }
        for line in lines {
            rows.push(format!(
                "{indent}{} {line}",
                if i == last { " " } else { g.bar }
            ));
        }
    }
    rows
}
fn nodes(root: &Path, args: &Args) -> io::Result<BTreeMap<u32, Node>> {
    let mut nodes = BTreeMap::new();
    let mut edges = vec![];
    for p in cli_proc::processes(root)? {
        nodes.insert(
            p.pid,
            Node {
                name: p.name.to_string_lossy().into_owned(),
                children: Vec::new(),
            },
        );
        edges.push((p.parent, p.pid));
        if !args.hide_threads
            && let Ok(task) = fs::read_dir(root.join(format!("proc/{}/task", p.pid)))
        {
            for entry in task.flatten() {
                let Some(tid) = entry
                    .file_name()
                    .to_str()
                    .and_then(|s| s.parse::<u32>().ok())
                else {
                    continue;
                };
                if tid != p.pid {
                    let name = fs::read_to_string(entry.path().join("comm"))
                        .unwrap_or_else(|_| p.name.to_string_lossy().into_owned());
                    nodes.insert(
                        tid,
                        Node {
                            name: format!("{{{}}}", name.trim_end()),
                            children: Vec::new(),
                        },
                    );
                    edges.push((p.pid, tid));
                }
            }
        }
    }
    for (parent, child) in edges {
        if parent != child
            && let Some(node) = nodes.get_mut(&parent)
        {
            node.children.push(child);
        }
    }
    Ok(nodes)
}
fn run(args: &Args) -> io::Result<ExitCode> {
    let root = cli_proc::root();
    let table = nodes(&root, args)?;
    let utf = args.display.drawing.unicode
        || (!args.display.drawing.ascii
            && ["LC_ALL", "LC_CTYPE", "LANG"]
                .iter()
                .find_map(|key| env::var(key).ok())
                .is_some_and(|s| s.to_ascii_uppercase().contains("UTF")));
    let g = if utf {
        Glyphs {
            single: "───",
            first: "─┬─",
            more: "├─",
            last: "└─",
            bar: "│",
        }
    } else {
        Glyphs {
            single: "---",
            first: "-+-",
            more: "|-",
            last: "`-",
            bar: "|",
        }
    };
    let mut stack = vec![(args.pid, false)];
    let mut seen = BTreeSet::new();
    let mut built = BTreeMap::new();
    while let Some((pid, finish)) = stack.pop() {
        let Some(node) = table.get(&pid) else {
            continue;
        };
        let mut children = node.children.clone();
        if args.numeric {
            children.sort_unstable();
        } else {
            children.sort_unstable_by_key(|c| (table.get(c).map(|n| &n.name), *c));
        }
        if finish {
            let rendered = children.iter().filter_map(|c| built.remove(c)).collect();
            let name = if args.pids {
                format!("{}({pid})", node.name)
            } else {
                node.name.clone()
            };
            built.insert(
                pid,
                render(&name, rendered, &g, !args.pids && !args.display.compact_not),
            );
        } else if seen.insert(pid) {
            stack.push((pid, true));
            stack.extend(children.iter().rev().map(|c| (*c, false)));
        }
    }
    if let Some(rows) = built.remove(&args.pid) {
        let mut out = io::stdout().lock();
        for row in rows {
            if !args.display.long && row.chars().count() >= 132 {
                let first = row.chars().take(131).collect::<String>();
                writeln!(out, "{first}+")?;
            } else {
                writeln!(out, "{row}")?;
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()))
}
