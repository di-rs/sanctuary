use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use cli_sysfs::{attribute, names, size};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(ValueEnum, Clone, Copy, PartialEq, Eq)]
enum Summary {
    Only,
    Never,
    Always,
}
#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Memory grouping, numeric units and table formatting are independent switches"
)]
struct Args {
    #[arg(
        short = 's',
        long,
        default_value = "/",
        help = "Read memory attributes beneath a Linux filesystem root"
    )]
    sysroot: PathBuf,
    #[arg(
        short = 'o',
        long,
        value_delimiter = ',',
        default_value = "RANGE,SIZE,STATE,REMOVABLE,BLOCK",
        help = "Select memory block columns"
    )]
    output: Vec<String>,
    #[arg(short = 'a', long, help = "List each block separately")]
    all: bool,
    #[arg(short = 'b', long, help = "Print sizes in bytes")]
    bytes: bool,
    #[arg(short = 'r', long, help = "Print raw unaligned columns")]
    raw: bool,
    #[arg(short = 'n', long, help = "Omit table headers")]
    noheadings: bool,
    #[arg(
        long,
        value_enum,
        help = "Print only totals, suppress totals or always include totals"
    )]
    summary: Option<Summary>,
}

struct Block {
    first: u64,
    last: u64,
    state: String,
    removable: String,
    node: String,
    zones: String,
}
impl Block {
    fn value(&self, field: &str, block_size: u64, bytes: bool) -> io::Result<String> {
        let v = match field {
            "RANGE" => {
                let start = self.first.saturating_mul(block_size);
                let end = self
                    .last
                    .saturating_add(1)
                    .saturating_mul(block_size)
                    .saturating_sub(1);
                format!("0x{start:016x}-0x{end:016x}")
            }
            "SIZE" => size(
                self.last
                    .saturating_sub(self.first)
                    .saturating_add(1)
                    .saturating_mul(block_size),
                bytes,
            ),
            "STATE" => self.state.clone(),
            "REMOVABLE" => self.removable.clone(),
            "NODE" => self.node.clone(),
            "ZONES" => self.zones.clone(),
            "BLOCK" if self.first == self.last => self.first.to_string(),
            "BLOCK" => format!("{}-{}", self.first, self.last),
            _ => return Err(io::Error::other(format!("unknown column: {field}"))),
        };
        Ok(v)
    }
    fn equivalent(&self, other: &Self, fields: &[String]) -> bool {
        self.last.checked_add(1) == Some(other.first)
            && fields.iter().all(|s| match s.as_str() {
                "STATE" => self.state == other.state,
                "REMOVABLE" => self.removable == other.removable,
                "NODE" => self.node == other.node,
                "ZONES" => self.zones == other.zones,
                _ => true,
            })
    }
}
fn inventory(root: &Path) -> io::Result<(u64, Vec<Block>)> {
    let base = root.join("sys/devices/system/memory");
    let width = u64::from_str_radix(
        attribute(&base, "block_size_bytes").trim_start_matches("0x"),
        16,
    )
    .map_err(io::Error::other)?;
    let mut blocks = Vec::new();
    for name in names(&base)? {
        let Some(number) = name.strip_prefix("memory").and_then(|s| s.parse().ok()) else {
            continue;
        };
        let dev = base.join(name);
        let state = attribute(&dev, "state");
        let removable = if state != "online" {
            String::new()
        } else if attribute(&dev, "removable") == "1" {
            "yes".to_owned()
        } else {
            "no".to_owned()
        };
        let node = names(&dev)?
            .into_iter()
            .find_map(|n| n.strip_prefix("node").map(str::to_owned))
            .unwrap_or_default();
        blocks.push(Block {
            first: number,
            last: number,
            state,
            removable,
            node,
            zones: attribute(&dev, "valid_zones"),
        });
    }
    blocks.sort_unstable_by_key(|b| b.first);
    Ok((width, blocks))
}
fn run(args: &Args, out: &mut impl Write) -> io::Result<()> {
    let (width, blocks) = inventory(&args.sysroot)?;
    let fields: Vec<_> = args.output.iter().map(|s| s.to_ascii_uppercase()).collect();
    let count = |state: &str| {
        u64::try_from(blocks.iter().filter(|b| b.state == state).count())
            .unwrap_or(u64::MAX)
            .saturating_mul(width)
    };
    let online = count("online");
    let offline = count("offline");
    if args.summary != Some(Summary::Only) {
        let mut grouped: Vec<Block> = Vec::new();
        for b in blocks {
            if !args.all
                && let Some(last) = grouped.last_mut()
                && last.equivalent(&b, &fields)
            {
                last.last = b.last;
            } else {
                grouped.push(b);
            }
        }
        let rows = grouped
            .iter()
            .map(|b| {
                fields
                    .iter()
                    .map(|f| b.value(f, width, args.bytes))
                    .collect()
            })
            .collect::<io::Result<Vec<_>>>()?;
        let right: Vec<_> = fields
            .iter()
            .map(|f| {
                matches!(
                    f.as_str(),
                    "SIZE" | "BLOCK" | "STATE" | "NODE" | "REMOVABLE"
                )
            })
            .collect();
        cli_sysfs::table(out, &fields, &rows, &right, args.raw, !args.noheadings)?;
    }
    if args.summary.is_some_and(|s| s != Summary::Never) || args.summary.is_none() && !args.raw {
        if args.summary != Some(Summary::Only) {
            out.write_all(b"\n")?;
        }
        for (label, value) in [
            ("Memory block size:", width),
            ("Total online memory:", online),
            ("Total offline memory:", offline),
        ] {
            writeln!(out, "{label:<24} {}", size(value, args.bytes))?;
        }
    }
    Ok(())
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let result = run(&Args::parse(), &mut out);
        out.flush()?;
        Ok(result.map_or_else(
            |e| {
                eprintln!("lsmem: {e}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        ))
    })
}
