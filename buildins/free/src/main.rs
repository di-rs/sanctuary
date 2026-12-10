use clap::Parser;
use cli_schema::Schema;
use std::{
    collections::HashMap,
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
struct Args {
    #[command(flatten)]
    unit: Unit,
    #[arg(short = 'w', long, help = "Show buffers and cache separately")]
    wide: bool,
    #[arg(short = 't', long, help = "Add a total row for RAM and swap")]
    total: bool,
    #[arg(long,action=clap::ArgAction::Help,help="Print help")]
    help: Option<bool>,
}

#[derive(clap::Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The mutually exclusive unit switches retain the free command interface"
)]
#[group(multiple = false)]
struct Unit {
    #[arg(short = 'b', long, help = "Print bytes")]
    bytes: bool,
    #[arg(short = 'k', long, help = "Print kibibytes")]
    kibi: bool,
    #[arg(short = 'm', long, help = "Print mebibytes")]
    mebi: bool,
    #[arg(short = 'g', long, help = "Print gibibytes")]
    gibi: bool,
    #[arg(short = 'h', long, help = "Use human-readable binary units")]
    human: bool,
}

impl Unit {
    fn format(&self, kib: u64) -> String {
        if self.bytes {
            return kib.saturating_mul(1024).to_string();
        }
        if self.human {
            if kib == 0 {
                return "0B".into();
            }
            let mut scale = 1u64;
            let mut unit = "Ki";
            for name in ["Mi", "Gi", "Ti", "Pi", "Ei"] {
                let next = scale.saturating_mul(1024);
                if kib < next {
                    break;
                }
                scale = next;
                unit = name;
            }
            let rounded = kib
                .saturating_add(scale / 2)
                .checked_div(scale)
                .unwrap_or(0);
            if rounded < 10 && scale > 1 {
                let tenths = u128::from(kib)
                    .saturating_mul(10)
                    .saturating_add(u128::from(scale / 2))
                    .checked_div(u128::from(scale))
                    .unwrap_or(0);
                return format!("{}.{}{unit}", tenths / 10, tenths % 10);
            }
            return format!("{rounded}{unit}");
        }
        if self.gibi {
            (kib >> 20).to_string()
        } else if self.mebi {
            (kib >> 10).to_string()
        } else {
            kib.to_string()
        }
    }
}

fn row(
    out: &mut impl Write,
    label: &str,
    values: impl IntoIterator<Item = String>,
) -> io::Result<()> {
    write!(out, "{label:<8}")?;
    for field in values {
        write!(out, "{field:>12}")?;
    }
    writeln!(out)
}

fn run(args: &Args) -> io::Result<()> {
    let text = cli_proc::read(&cli_proc::root(), "meminfo")?;
    let data: HashMap<_, u64> = text
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            Some((key, value.split_whitespace().next()?.parse().ok()?))
        })
        .collect();
    let total = *data
        .get("MemTotal")
        .ok_or_else(|| io::Error::other("missing MemTotal"))?;
    let get = |key: &str| data.get(key).copied().unwrap_or_default();
    let available = data
        .get("MemAvailable")
        .copied()
        .unwrap_or_else(|| get("MemFree"));
    let used = total.saturating_sub(available);
    let free = get("MemFree");
    let (buffers, cache) = (
        get("Buffers"),
        get("Cached").saturating_add(get("SReclaimable")),
    );
    let mut heading = vec!["total", "used", "free", "shared"];
    let mut ram = vec![total, used, free, get("Shmem")];
    if args.wide {
        heading.extend(["buffers", "cache"]);
        ram.extend([buffers, cache]);
    } else {
        heading.push("buff/cache");
        ram.push(buffers.saturating_add(cache));
    }
    heading.push("available");
    ram.push(available);
    let mut out = io::stdout().lock();
    row(&mut out, "", heading.into_iter().map(str::to_owned))?;
    row(
        &mut out,
        "Mem:",
        ram.into_iter().map(|n| args.unit.format(n)),
    )?;
    let swap = get("SwapTotal");
    let swap_free = get("SwapFree");
    let swap_used = swap.saturating_sub(swap_free);
    row(
        &mut out,
        "Swap:",
        [swap, swap_used, swap_free].map(|n| args.unit.format(n)),
    )?;
    if args.total {
        row(
            &mut out,
            "Total:",
            [
                total.saturating_add(swap),
                used.saturating_add(swap_used),
                free.saturating_add(swap_free),
            ]
            .map(|n| args.unit.format(n)),
        )?;
    }
    Ok(())
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| ExitCode::SUCCESS))
}
