use clap::Parser;
use cli_schema::Schema;
use nix::unistd::{PathconfVar, SysconfVar, pathconf, sysconf};
use std::{
    ffi::c_long,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(help = "Configuration variable to query")]
    name: String,
    #[arg(help = "File or directory for a filesystem variable")]
    path: Option<PathBuf>,
}

fn query(args: &Args) -> Result<Option<c_long>, String> {
    let name = args.name.as_str();
    let path_var = match name {
        "NAME_MAX" => Some(PathconfVar::NAME_MAX),
        "PATH_MAX" => Some(PathconfVar::PATH_MAX),
        "LINK_MAX" => Some(PathconfVar::LINK_MAX),
        "PIPE_BUF" => Some(PathconfVar::PIPE_BUF),
        "MAX_CANON" => Some(PathconfVar::MAX_CANON),
        "MAX_INPUT" => Some(PathconfVar::MAX_INPUT),
        _ => None,
    };
    if let Some(var) = path_var {
        let path = args
            .path
            .as_deref()
            .ok_or_else(|| format!("{name} requires a path"))?;
        return pathconf(path, var).map_err(|error| format!("{}: {error}", path.display()));
    }
    if args.path.is_some() {
        return Err(format!("{name} does not accept a path"));
    }
    let var = match name {
        "CHAR_BIT" => return Ok(Some(8)),
        "LONG_BIT" => return Ok(Some(if c_long::BITS == 32 { 32 } else { 64 })),
        "ARG_MAX" => SysconfVar::ARG_MAX,
        "CHILD_MAX" => SysconfVar::CHILD_MAX,
        "CLK_TCK" => SysconfVar::CLK_TCK,
        "NGROUPS_MAX" => SysconfVar::NGROUPS_MAX,
        "OPEN_MAX" => SysconfVar::OPEN_MAX,
        "PAGE_SIZE" | "PAGESIZE" => SysconfVar::PAGE_SIZE,
        "STREAM_MAX" => SysconfVar::STREAM_MAX,
        #[cfg(target_os = "linux")]
        "_NPROCESSORS_CONF" => SysconfVar::_NPROCESSORS_CONF,
        #[cfg(target_os = "linux")]
        "_NPROCESSORS_ONLN" => SysconfVar::_NPROCESSORS_ONLN,
        _ => return Err(format!("unknown variable: {name}")),
    };
    sysconf(var).map_err(|error| format!("{name}: {error}"))
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut output = io::stdout().lock();
        match query(&Args::parse()) {
            Ok(Some(value)) => writeln!(output, "{value}")?,
            Ok(None) => writeln!(output, "undefined")?,
            Err(error) => {
                eprintln!("getconf: {error}");
                return Ok(ExitCode::FAILURE);
            }
        }
        Ok(ExitCode::SUCCESS)
    })
}
