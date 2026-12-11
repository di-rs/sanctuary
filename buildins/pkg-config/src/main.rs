mod metadata;

use clap::Parser;
use cli_schema::Schema;
use metadata::{Package, Requirement};
use std::{
    collections::{HashMap, HashSet},
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag selects a standard pkg-config query"
)]
struct Args {
    #[arg(long, help = "Print compiler flags")]
    cflags: bool,
    #[arg(long, help = "Print linker flags")]
    libs: bool,
    #[arg(long = "static", help = "Include private link dependencies and flags")]
    static_link: bool,
    #[arg(long, help = "Return the status of the requested dependencies")]
    exists: bool,
    #[arg(long, help = "Print package versions")]
    modversion: bool,
    #[arg(long, value_name = "NAME", help = "Print a package variable")]
    variable: Option<String>,
    #[arg(long, value_name = "VERSION", help = "Check a minimum version")]
    atleast_version: Option<String>,
    #[arg(long, value_name = "VERSION", help = "Check a maximum version")]
    max_version: Option<String>,
    #[arg(long, value_name = "VERSION", help = "Check an exact version")]
    exact_version: Option<String>,
    #[arg(
        required = true,
        value_name = "MODULE",
        help = "Module requirements or .pc file paths"
    )]
    modules: Vec<String>,
}

#[derive(Clone, Copy)]
enum Dependencies {
    Requested,
    Public,
    All,
}

impl Dependencies {
    const fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Requested => &[],
            Self::Public => &["Requires"],
            Self::All => &["Requires", "Requires.private"],
        }
    }
}

fn visit(
    req: &Requirement,
    dependencies: Dependencies,
    nodes: &mut HashMap<String, Package>,
    order: &mut Vec<String>,
    seen: &mut HashSet<String>,
    depth: usize,
) -> io::Result<()> {
    if depth > 256 {
        return Err(io::Error::other("dependency depth exceeds 256"));
    }
    if !nodes.contains_key(&req.name) {
        nodes.insert(req.name.clone(), metadata::load(&req.name)?);
    }
    let node = nodes
        .get(&req.name)
        .ok_or_else(|| io::Error::other("missing package metadata"))?;
    if let Some((op, expected)) = &req.relation {
        let version = node
            .fields
            .get("Version")
            .ok_or_else(|| io::Error::other("missing package version"))?;
        if !metadata::satisfies(version, op, expected) {
            return Err(io::Error::other(format!(
                "{} {version} does not satisfy {op} {expected}",
                req.name
            )));
        }
    }
    if !seen.insert(req.name.clone()) {
        return Ok(());
    }
    let mut deps = Vec::new();
    for field in dependencies.fields() {
        if let Some(value) = node.fields.get(*field) {
            deps.extend(metadata::requirements(value)?);
        }
    }
    for child in deps.iter().rev() {
        visit(
            child,
            dependencies,
            nodes,
            order,
            seen,
            depth.saturating_add(1),
        )?;
    }
    order.push(req.name.clone());
    Ok(())
}

fn order(
    reqs: &[Requirement],
    dependencies: Dependencies,
    nodes: &mut HashMap<String, Package>,
) -> io::Result<Vec<String>> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for req in reqs.iter().rev() {
        visit(req, dependencies, nodes, &mut result, &mut seen, 0)?;
    }
    Ok(result)
}

fn is_grouped_flag(word: &str) -> bool {
    !word.starts_with('-')
        || [
            "-framework",
            "-isystem",
            "-idirafter",
            "-pthread",
            "-Wa,",
            "-Wl,",
            "-Wp,",
            "-trigraphs",
            "-pedantic",
            "-ansi",
            "-std=",
            "-stdlib=",
            "-include",
            "-nostdinc",
            "-nostdlibinc",
            "-nobuiltininc",
        ]
        .iter()
        .any(|prefix| word.starts_with(prefix))
}

fn flag_fragments(value: &str) -> io::Result<Vec<Vec<String>>> {
    let words = shlex::split(value).ok_or_else(|| io::Error::other("malformed quoted flags"))?;
    let mut words = words.into_iter().peekable();
    let mut fragments = Vec::new();
    while let Some(word) = words.next() {
        let grouped = is_grouped_flag(&word);
        let mut fragment = vec![word];
        if grouped {
            while let Some(operand) = words.next_if(|next| is_grouped_flag(next)) {
                fragment.push(operand);
            }
        }
        fragments.push(fragment);
    }
    Ok(fragments)
}

fn flags(
    order: &[String],
    nodes: &HashMap<String, Package>,
    compiler: bool,
    args: &Args,
) -> io::Result<Vec<String>> {
    let fields = if compiler {
        vec!["Cflags"]
    } else if args.static_link {
        vec!["Libs", "Libs.private"]
    } else {
        vec!["Libs"]
    };
    let mut all = Vec::new();
    let mut search_paths = HashSet::new();
    for name in order.iter().rev() {
        let node = nodes
            .get(name)
            .ok_or_else(|| io::Error::other("missing package"))?;
        for field in &fields {
            if let Some(value) = node.fields.get(*field) {
                let private = *field == "Libs.private";
                for fragment in flag_fragments(value)? {
                    if let [flag] = fragment.as_slice()
                        && flag.len() > 2
                        && (flag.starts_with("-I") || flag.starts_with("-L"))
                        && !search_paths.insert(flag.clone())
                        && !private
                    {
                        continue;
                    }
                    all.push((fragment, private));
                }
            }
        }
    }
    let mut seen = HashSet::new();
    all.reverse();
    all.retain(|(fragment, private)| {
        let Some(first) = fragment.first() else {
            return false;
        };
        if matches!(first.as_str(), "-I/usr/include" | "-L/usr/lib") {
            return false;
        }
        let attached = ["-D", "-l"].iter().any(|prefix| {
            first
                .strip_prefix(prefix)
                .is_some_and(|operand| !operand.is_empty())
        });
        let grouped = !private && first.starts_with('-') && is_grouped_flag(first);
        !(attached || grouped) || seen.insert(fragment.clone())
    });
    all.reverse();
    Ok(all.into_iter().flat_map(|(fragment, _)| fragment).collect())
}

fn write_flags(out: &mut impl Write, flags: &[String]) -> io::Result<()> {
    for (i, token) in flags.iter().enumerate() {
        if i > 0 {
            out.write_all(b" ")?;
        }
        for c in token.chars() {
            if !(c.is_alphanumeric()
                || matches!(c, '_' | '-' | '.' | '/' | ':' | '+' | ',' | '=' | '@' | '%'))
            {
                out.write_all(b"\\")?;
            }
            write!(out, "{c}")?;
        }
    }
    Ok(())
}

fn run(args: &Args) -> io::Result<()> {
    let requirements = metadata::requirements(&args.modules.join(" "))?;
    if requirements.is_empty() {
        return Err(io::Error::other("missing module"));
    }
    let mut nodes = HashMap::new();
    let metadata_only = (args.modversion || args.variable.is_some()) && !args.cflags && !args.libs;
    let dependencies = if metadata_only {
        Dependencies::Requested
    } else {
        Dependencies::All
    };
    let resolved = order(&requirements, dependencies, &mut nodes)?;
    for req in &requirements {
        let version = nodes
            .get(&req.name)
            .and_then(|n| n.fields.get("Version"))
            .ok_or_else(|| io::Error::other("missing package version"))?;
        for (constraint, op) in [
            (&args.atleast_version, ">="),
            (&args.max_version, "<="),
            (&args.exact_version, "="),
        ] {
            if constraint
                .as_ref()
                .is_some_and(|expected| !metadata::satisfies(version, op, expected))
            {
                return Err(io::Error::other("package version mismatch"));
            }
        }
    }
    let mut out = io::stdout().lock();
    for req in &requirements {
        let node = nodes
            .get(&req.name)
            .ok_or_else(|| io::Error::other("missing package"))?;
        if args.modversion {
            writeln!(
                out,
                "{}",
                node.fields.get("Version").map_or("", String::as_str)
            )?;
        }
        if let Some(name) = &args.variable {
            writeln!(
                out,
                "{}",
                node.variables.get(name).map_or("", String::as_str)
            )?;
        }
    }
    if args.cflags || args.libs {
        let compiler = if args.cflags {
            flags(&resolved, &nodes, true, args)?
        } else {
            Vec::new()
        };
        let linker = if args.libs {
            let public;
            let sequence = if args.static_link {
                &resolved
            } else {
                public = order(&requirements, Dependencies::Public, &mut nodes)?;
                &public
            };
            flags(sequence, &nodes, false, args)?
        } else {
            Vec::new()
        };
        write_flags(&mut out, &compiler)?;
        if args.cflags && args.libs {
            out.write_all(b" ")?;
        }
        write_flags(&mut out, &linker)?;
        writeln!(out)?;
    }
    out.flush()
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        match run(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                if args.cflags || args.libs || args.modversion || args.variable.is_some() {
                    eprintln!("pkg-config: {error}");
                }
                ExitCode::FAILURE
            }
        }
    })
}
