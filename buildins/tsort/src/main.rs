use clap::Parser;
use cli_schema::Schema;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        value_name = "FILE",
        help = "Read whitespace-separated dependency pairs from FILE, or - for standard input"
    )]
    file: Option<PathBuf>,
}

#[derive(Default)]
struct Node<'a> {
    after: BTreeSet<&'a [u8]>,
    indegree: usize,
}

fn order(data: &[u8], out: &mut impl Write) -> io::Result<ExitCode> {
    let mut graph = BTreeMap::<&[u8], Node<'_>>::new();
    let mut words = data
        .split(u8::is_ascii_whitespace)
        .filter(|word| !word.is_empty());
    while let Some(left) = words.next() {
        let right = words
            .next()
            .ok_or_else(|| io::Error::other("input contains an odd number of tokens"))?;
        let node = graph.entry(left).or_default();
        if left != right && node.after.insert(right) {
            let target = graph.entry(right).or_default();
            target.indegree = target.indegree.saturating_add(1);
        }
    }
    let mut ready: BTreeSet<_> = graph
        .iter()
        .filter(|(_, node)| node.indegree == 0)
        .map(|(&name, _)| name)
        .collect();
    let mut status = ExitCode::SUCCESS;
    while !graph.is_empty() {
        let next = ready.pop_first().or_else(|| {
            status = ExitCode::FAILURE;
            eprintln!("tsort: input contains a loop");
            graph.keys().next().copied()
        });
        let Some(key) = next else { break };
        if let Some(node) = graph.remove(key) {
            out.write_all(key)?;
            out.write_all(b"\n")?;
            for dependent in node.after {
                if let Some(child) = graph.get_mut(dependent) {
                    child.indegree = child.indegree.saturating_sub(1);
                    if child.indegree == 0 {
                        ready.insert(dependent);
                    }
                }
            }
        }
    }
    Ok(status)
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut out = io::BufWriter::new(io::stdout().lock());
        let mut data = Vec::new();
        cli_input::for_each(args.file.as_slice(), |input| {
            input.read_to_end(&mut data).map(|_| ())
        })?;
        let status = order(&data, &mut out)?;
        out.flush()?;
        Ok(status)
    })
}
