use clap::Parser;
use cli_schema::Schema;
use id::{Identity, group_name};
use std::{
    ffi::{OsStr, OsString},
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        value_name = "USER",
        help = "Accounts whose group memberships to print"
    )]
    users: Vec<OsString>,
}

fn show(out: &mut impl Write, user: Option<&OsStr>) -> io::Result<bool> {
    let groups = Identity::resolve(user)?.group_ids()?;
    if let Some(name) = user {
        out.write_all(name.as_encoded_bytes())?;
        out.write_all(b" : ")?;
    }
    let mut complete = true;
    let mut separator = &b""[..];
    for group in groups {
        out.write_all(separator)?;
        if let Some(name) = group_name(group) {
            out.write_all(name.as_encoded_bytes())?;
        } else {
            eprintln!("groups: no name for group ID {group}");
            write!(out, "{group}")?;
            complete = false;
        }
        separator = b" ";
    }
    out.write_all(b"\n")?;
    Ok(complete)
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut out = io::stdout().lock();
        let users = args.users.iter().map(|user| Some(user.as_os_str()));
        let mut complete = true;
        for user in users.chain(args.users.is_empty().then_some(None)) {
            match show(&mut out, user) {
                Ok(found) => complete &= found,
                Err(error) => {
                    eprintln!("groups: {error}");
                    complete = false;
                }
            }
        }
        out.flush()?;
        Ok(if complete {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    })
}
