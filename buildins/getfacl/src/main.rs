use clap::Parser;
use cli_schema::Schema;
use std::{
    fs,
    io::{self, Write},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each field maps to an independent command-line switch."
)]
struct Args {
    #[arg(short = 'c', long, help = "Skip file, owner and group headers")]
    omit_header: bool,
    #[arg(short = 'n', long, help = "Use numeric user and group identifiers")]
    numeric: bool,
    #[arg(short = 'p', long, help = "Keep leading slashes in file names")]
    absolute_names: bool,
    #[arg(short = 'a', long, help = "Display access ACLs")]
    access: bool,
    #[arg(short = 'd', long, help = "Display default ACLs")]
    default: bool,
    #[arg(required = true, help = "Files and directories to inspect")]
    paths: Vec<PathBuf>,
}

const fn perms(bits: u16) -> [u8; 3] {
    [
        if bits & 4 == 0 { b'-' } else { b'r' },
        if bits & 2 == 0 { b'-' } else { b'w' },
        if bits & 1 == 0 { b'-' } else { b'x' },
    ]
}
fn identity(id: u32, user: bool, numeric: bool) -> Vec<u8> {
    let name = if numeric {
        None
    } else if user {
        uzers::get_user_by_uid(id).map(|v| v.name().as_bytes().to_vec())
    } else {
        uzers::get_group_by_gid(id).map(|v| v.name().as_bytes().to_vec())
    };
    name.unwrap_or_else(|| id.to_string().into_bytes())
}
#[derive(Clone, Copy)]
struct Entry {
    tag: u16,
    perm: u16,
    id: u32,
}

#[cfg(target_os = "linux")]
fn entries(raw: &[u8]) -> io::Result<Vec<Entry>> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid Linux POSIX ACL");
    let data = raw.strip_prefix(&2_u32.to_le_bytes()).ok_or_else(invalid)?;
    let mut blocks = data.chunks_exact(8);
    let mut result = Vec::new();
    for block in &mut blocks {
        let &[a, b, c, d, e, f, g, h] = block else {
            return Err(invalid());
        };
        let tag = u16::from_le_bytes([a, b]);
        let perm = u16::from_le_bytes([c, d]);
        if !matches!(tag, 1 | 2 | 4 | 8 | 16 | 32) || perm > 7 {
            return Err(invalid());
        }
        result.push(Entry {
            tag,
            perm,
            id: u32::from_le_bytes([e, f, g, h]),
        });
    }
    if !blocks.remainder().is_empty() {
        return Err(invalid());
    }
    Ok(result)
}

fn write_entries(
    entries: &[Entry],
    default: bool,
    numeric: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    let mask = entries.iter().find(|e| e.tag == 16).map_or(7, |e| e.perm);
    for entry in entries {
        let mut line = Vec::new();
        if default {
            line.extend_from_slice(b"default:");
        }
        line.extend_from_slice(match entry.tag {
            1 | 2 => b"user:",
            4 | 8 => b"group:",
            16 => b"mask:",
            _ => b"other:",
        });
        if matches!(entry.tag, 2 | 8) {
            line.extend(identity(entry.id, entry.tag == 2, numeric));
        }
        line.push(b':');
        line.extend(perms(entry.perm));
        if matches!(entry.tag, 2 | 4 | 8) && entry.perm & mask != entry.perm {
            line.push(b'\t');
            line.extend_from_slice(b"#effective:");
            line.extend(perms(entry.perm & mask));
        }
        line.push(b'\n');
        out.write_all(&line)?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn acl(path: &Path, name: &str) -> io::Result<Option<Vec<Entry>>> {
    match xattr::get_deref(path, name) {
        Ok(Some(data)) => entries(&data).map(Some),
        Ok(None) => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::Unsupported => Ok(None),
        Err(e) => Err(e),
    }
}

fn report(args: &Args, path: &Path, out: &mut impl Write, warned: &mut bool) -> io::Result<()> {
    let meta = fs::metadata(path)?;
    if !args.omit_header {
        let raw = path.as_os_str().as_bytes();
        let name = if !args.absolute_names && path.is_absolute() {
            if !*warned {
                eprintln!("getfacl: Removing leading '/' from absolute path names");
                *warned = true;
            }
            raw.strip_prefix(b"/").unwrap_or(raw)
        } else {
            raw
        };
        out.write_all(b"# file: ")?;
        out.write_all(name)?;
        out.write_all(b"\n# owner: ")?;
        out.write_all(&identity(meta.uid(), true, args.numeric))?;
        out.write_all(b"\n# group: ")?;
        out.write_all(&identity(meta.gid(), false, args.numeric))?;
        out.write_all(b"\n")?;
        if meta.mode() & 0o7000 != 0 {
            writeln!(
                out,
                "# flags: {}{}{}",
                if meta.mode() & 0o4000 == 0 { '-' } else { 's' },
                if meta.mode() & 0o2000 == 0 { '-' } else { 's' },
                if meta.mode() & 0o1000 == 0 { '-' } else { 't' }
            )?;
        }
    }
    let access_enabled = args.access || !args.default;
    let written = !args.omit_header || access_enabled;
    if access_enabled {
        let basic = || {
            [(1, 6), (4, 3), (32, 0)]
                .map(|(tag, shift)| Entry {
                    tag,
                    perm: u16::try_from((meta.mode() >> shift) & 7).unwrap_or_default(),
                    id: 0,
                })
                .to_vec()
        };
        #[cfg(target_os = "linux")]
        let access = acl(path, "system.posix_acl_access")?.unwrap_or_else(basic);
        #[cfg(not(target_os = "linux"))]
        let access = basic();
        write_entries(&access, false, args.numeric, out)?;
    }
    #[cfg(target_os = "linux")]
    let written = if (args.default || !args.access)
        && meta.is_dir()
        && let Some(default) = acl(path, "system.posix_acl_default")?
    {
        write_entries(&default, access_enabled, args.numeric, out)?;
        true
    } else {
        written
    };
    if written {
        out.write_all(b"\n")?;
    }
    Ok(())
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut out = io::stdout().lock();
        let mut warned = false;
        let mut status = ExitCode::SUCCESS;
        for path in &args.paths {
            if let Err(e) = report(&args, path, &mut out, &mut warned) {
                eprintln!("getfacl: {}: {e}", path.display());
                status = ExitCode::FAILURE;
            }
        }
        Ok(status)
    })
}
