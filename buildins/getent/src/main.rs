use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use nix::unistd::{Gid, Group, Uid, User};
use std::{
    fs::File,
    io::{self, BufRead, Write},
    net::{IpAddr, Ipv4Addr},
    path::Path,
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq)]
enum Database {
    Passwd,
    Group,
    Hosts,
    Protocols,
    Services,
    Networks,
}
impl Database {
    const fn path(self) -> &'static str {
        match self {
            Self::Passwd => "/etc/passwd",
            Self::Group => "/etc/group",
            Self::Hosts => "/etc/hosts",
            Self::Protocols => "/etc/protocols",
            Self::Services => "/etc/services",
            Self::Networks => "/etc/networks",
        }
    }
}
#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short='s',long,value_parser=["files"],help="Use local text database records")]
    service: Option<String>,
    #[arg(value_enum, help = "Select the database to query")]
    database: Database,
    #[arg(
        value_name = "KEY",
        help = "Look up names or numbers in order; omit keys to enumerate local records"
    )]
    keys: Vec<String>,
}
fn account(database: Database, key: &str) -> io::Result<Option<String>> {
    let raw = key.parse::<u32>().ok();
    if database == Database::Passwd {
        let user = raw.map_or_else(
            || User::from_name(key),
            |uid| User::from_uid(Uid::from_raw(uid)),
        )?;
        return Ok(user.map(|u| {
            format!(
                "{}:{}:{}:{}:{}:{}:{}",
                u.name,
                u.passwd.to_string_lossy(),
                u.uid,
                u.gid,
                u.gecos.to_string_lossy(),
                u.dir.display(),
                u.shell.display()
            )
        }));
    }
    let group = raw.map_or_else(
        || Group::from_name(key),
        |gid| Group::from_gid(Gid::from_raw(gid)),
    )?;
    Ok(group.map(|g| {
        format!(
            "{}:{}:{}:{}",
            g.name,
            g.passwd.to_string_lossy(),
            g.gid,
            g.mem.join(",")
        )
    }))
}
fn network(address: &str) -> String {
    let mut octets = [0u8; 4];
    for (out, part) in octets.iter_mut().zip(address.split('.')) {
        let Ok(value) = part.parse::<u8>() else {
            return address.to_owned();
        };
        *out = value;
    }
    Ipv4Addr::from(octets).to_string()
}
struct Record {
    keys: Vec<String>,
    text: String,
    ipv6: bool,
}
fn record(db: Database, line: &str) -> Option<Record> {
    let raw = line.split('#').next()?.trim();
    if raw.is_empty() {
        return None;
    }
    if matches!(db, Database::Passwd | Database::Group) {
        let parts: Vec<_> = raw.split(':').collect();
        if parts.len() != if db == Database::Passwd { 7 } else { 4 } {
            return None;
        }
        return Some(Record {
            keys: vec![
                parts.first()?.to_string(),
                parts.get(2)?.parse::<u32>().ok()?.to_string(),
            ],
            text: raw.to_owned(),
            ipv6: false,
        });
    }
    let fields: Vec<_> = raw.split_ascii_whitespace().collect();
    let [first, second, aliases @ ..] = fields.as_slice() else {
        return None;
    };
    let mut keys = vec![(*first).to_owned()];
    keys.extend(aliases.iter().map(|a| (*a).to_owned()));
    let mut ipv6 = false;
    let address = match db {
        Database::Hosts => {
            let ip = first.parse::<IpAddr>().ok()?;
            ipv6 = ip.is_ipv6();
            keys.push((*second).to_owned());
            let names = std::iter::once(*second)
                .chain(aliases.iter().copied())
                .collect::<Vec<_>>()
                .join(" ");
            return Some(Record {
                keys,
                text: format!("{ip:<15} {names}"),
                ipv6,
            });
        }
        Database::Networks => network(second),
        Database::Services => {
            let (port, protocol) = second.split_once('/')?;
            for key in keys.clone() {
                keys.push(format!("{key}/{protocol}"));
            }
            keys.push(port.to_owned());
            (*second).to_owned()
        }
        Database::Protocols => second.parse::<u32>().ok()?.to_string(),
        Database::Passwd | Database::Group => return None,
    };
    keys.push(address.clone());
    let tail = if aliases.is_empty() {
        String::new()
    } else {
        format!(" {}", aliases.join(" "))
    };
    Some(Record {
        keys,
        text: format!("{first:<21} {address}{tail}"),
        ipv6,
    })
}
fn run(args: &Args, out: &mut impl Write) -> io::Result<ExitCode> {
    let mut found = true;
    if args.service.is_none()
        && !args.keys.is_empty()
        && matches!(args.database, Database::Passwd | Database::Group)
    {
        for key in &args.keys {
            if let Some(line) = account(args.database, key)? {
                writeln!(out, "{line}")?;
            } else {
                found = false;
            }
        }
    } else {
        let stream = io::BufReader::new(File::open(Path::new(args.database.path()))?);
        if args.keys.is_empty() {
            for line in stream.lines() {
                if let Some(entry) = record(args.database, &line?) {
                    writeln!(out, "{}", entry.text)?;
                }
            }
        } else {
            let records = stream
                .lines()
                .filter_map(|line| match line {
                    Ok(l) => record(args.database, &l).map(Ok),
                    Err(e) => Some(Err(e)),
                })
                .collect::<io::Result<Vec<_>>>()?;
            for key in &args.keys {
                let mut matching = records.iter().filter(|r| r.keys.iter().any(|v| v == key));
                let first = matching.next();
                let selected = if args.database == Database::Hosts
                    && key.parse::<IpAddr>().is_err()
                    && first.is_some_and(|r| !r.ipv6)
                {
                    matching.find(|r| r.ipv6).or(first)
                } else {
                    first
                };
                if let Some(r) = selected {
                    writeln!(out, "{}", r.text)?;
                } else {
                    found = false;
                }
            }
        }
    }
    Ok(if found {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    })
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let status = run(&Args::parse(), &mut out).unwrap_or_else(|e| {
            eprintln!("getent: {e}");
            ExitCode::FAILURE
        });
        out.flush()?;
        Ok(status)
    })
}
