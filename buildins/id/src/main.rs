use clap::{ArgGroup, Parser};
use cli_schema::Schema;
use id::{Identity, group_name, user_name};
use std::{
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

#[expect(
    clippy::struct_excessive_bools,
    reason = "Each field represents a separate command-line switch"
)]
#[derive(Parser, Schema)]
#[command(version, about, group(ArgGroup::new("selection").args(["user", "group", "groups"])))]
struct Args {
    #[arg(short, long, help = "Print the user identity")]
    user: bool,
    #[arg(short, long, help = "Print the primary group identity")]
    group: bool,
    #[arg(short = 'G', long, help = "Print all group identities")]
    groups: bool,
    #[arg(
        short,
        long,
        requires = "selection",
        help = "Print names instead of IDs"
    )]
    name: bool,
    #[arg(
        short,
        long,
        requires = "selection",
        help = "Select the real user or group identity"
    )]
    real: bool,
    #[arg(value_name = "USER", help = "Inspect a named account or numeric UID")]
    account: Option<OsString>,
}

fn field(out: &mut impl Write, id: u32, name: Option<OsString>) -> io::Result<()> {
    write!(out, "{id}")?;
    if let Some(value) = name {
        out.write_all(b"(")?;
        out.write_all(value.as_encoded_bytes())?;
        out.write_all(b")")?;
    }
    Ok(())
}

fn summary(out: &mut impl Write, ids: &Identity) -> io::Result<()> {
    out.write_all(b"uid=")?;
    field(out, ids.uid, user_name(ids.uid))?;
    out.write_all(b" gid=")?;
    field(out, ids.gid, group_name(ids.gid))?;
    if ids.euid != ids.uid {
        out.write_all(b" euid=")?;
        field(out, ids.euid, user_name(ids.euid))?;
    }
    if ids.egid != ids.gid {
        out.write_all(b" egid=")?;
        field(out, ids.egid, group_name(ids.egid))?;
    }
    let mut separator = &b" groups="[..];
    for group in ids.group_ids()? {
        out.write_all(separator)?;
        field(out, group, group_name(group))?;
        separator = b",";
    }
    out.write_all(b"\n")
}

fn report(args: &Args) -> io::Result<ExitCode> {
    let ids = Identity::resolve(args.account.as_deref())?;
    let mut out = io::stdout().lock();
    let numbers = if args.user {
        vec![if args.real { ids.uid } else { ids.euid }]
    } else if args.group {
        vec![if args.real { ids.gid } else { ids.egid }]
    } else if args.groups {
        ids.group_ids()?
    } else {
        summary(&mut out, &ids)?;
        return Ok(ExitCode::SUCCESS);
    };
    let mut status = ExitCode::SUCCESS;
    let mut separator = &b""[..];
    for number in numbers {
        out.write_all(separator)?;
        if args.name {
            if let Some(name) = if args.user {
                user_name(number)
            } else {
                group_name(number)
            } {
                out.write_all(name.as_encoded_bytes())?;
            } else {
                eprintln!("id: no name for ID {number}");
                write!(out, "{number}")?;
                status = ExitCode::FAILURE;
            }
        } else {
            write!(out, "{number}")?;
        }
        separator = b" ";
    }
    out.write_all(b"\n")?;
    Ok(status)
}

fn main() -> ExitCode {
    Args::run(|| {
        report(&Args::parse()).unwrap_or_else(|error| {
            eprintln!("id: {error}");
            ExitCode::FAILURE
        })
    })
}
