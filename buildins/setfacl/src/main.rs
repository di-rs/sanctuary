use clap::{ArgGroup, Parser};
use cli_schema::Schema;
use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};
#[derive(Parser, Schema)]
#[command(version, about, group(ArgGroup::new("action").required(true).args(["modify","remove","remove_all","remove_default"])))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "These fields represent independent CLI flags."
)]
struct Args {
    #[arg(short = 'm', long, help = "Add or update comma-separated ACL entries")]
    modify: Option<String>,
    #[arg(short = 'x', long, help = "Remove comma-separated ACL entries")]
    remove: Option<String>,
    #[arg(short = 'b', long, help = "Remove extended entries and default ACL")]
    remove_all: bool,
    #[arg(short = 'k', long, help = "Remove the directory default ACL")]
    remove_default: bool,
    #[arg(short = 'd', long, help = "Modify the default ACL")]
    default: bool,
    #[arg(short = 'n', long, help = "Preserve the current permission mask")]
    no_mask: bool,
    #[arg(required = true, help = "Files or directories to update")]
    paths: Vec<PathBuf>,
}
const BASE: u32 = u32::MAX;
type Key = (u16, u32);
type Acl = BTreeMap<Key, u16>;
type Change = (Key, Option<u16>);
fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}
fn perms(s: &str) -> io::Result<u16> {
    if s.len() == 1
        && let Ok(value) = u16::from_str_radix(s, 8)
    {
        return Ok(value);
    }
    if s.is_empty() || s.len() > 3 {
        return Err(invalid("invalid permissions"));
    }
    s.bytes().try_fold(0, |n, b| {
        Ok(n | match b {
            b'r' => 4,
            b'w' => 2,
            b'x' => 1,
            b'-' => 0,
            _ => return Err(invalid("invalid permissions")),
        })
    })
}
fn key(tag: &str, who: &str) -> io::Result<Key> {
    let base = match tag {
        "user" | "u" => 1,
        "group" | "g" => 4,
        "mask" | "m" => 16,
        "other" | "o" => 32,
        _ => return Err(invalid("invalid entry tag")),
    };
    if who.is_empty() {
        return Ok((base, BASE));
    }
    if !matches!(base, 1 | 4) {
        return Err(invalid("unexpected qualifier"));
    }
    let id = who
        .parse::<u32>()
        .ok()
        .or_else(|| {
            if base == 1 {
                uzers::get_user_by_name(who).map(|u| u.uid())
            } else {
                uzers::get_group_by_name(who).map(|g| g.gid())
            }
        })
        .filter(|&n| n != BASE)
        .ok_or_else(|| invalid("unknown user or group"))?;
    Ok((if base == 1 { 2 } else { 8 }, id))
}
fn parse(args: &Args) -> io::Result<Vec<Change>> {
    let Some(spec) = args.modify.as_ref().or(args.remove.as_ref()) else {
        return Ok(Vec::new());
    };
    spec.split(',')
        .map(|s| {
            let mut parts = s.split(':');
            let tag = parts.next().unwrap_or_default();
            let who = parts.next().ok_or_else(|| invalid("missing qualifier"))?;
            let k = key(tag, who)?;
            let p = if args.modify.is_some() {
                Some(perms(
                    parts.next().ok_or_else(|| invalid("missing permissions"))?,
                )?)
            } else {
                None
            };
            if parts.next().is_some() || (p.is_none() && matches!(k.0, 1 | 4 | 32)) {
                return Err(invalid("invalid ACL entry"));
            }
            Ok((k, p))
        })
        .collect()
}
fn basic(mode: u32) -> Acl {
    [(1, 6), (4, 3), (32, 0)]
        .map(|(tag, shift)| {
            (
                (tag, BASE),
                u16::try_from((mode >> shift) & 7).unwrap_or_default(),
            )
        })
        .into_iter()
        .collect()
}
fn update(acl: &mut Acl, changes: &[Change], no_mask: bool) {
    for &(k, p) in changes {
        if let Some(p) = p {
            acl.insert(k, p);
        } else {
            acl.remove(&k);
        }
    }
    let extended = acl.keys().any(|k| matches!(k.0, 2 | 8));
    if extended && !acl.contains_key(&(16, BASE)) && !changes.iter().any(|(k, _)| k.0 == 16) {
        acl.insert((16, BASE), acl.get(&(4, BASE)).copied().unwrap_or_default());
    }
    if (extended || acl.contains_key(&(16, BASE)))
        && !no_mask
        && !changes.iter().any(|(k, _)| k.0 == 16)
    {
        let mask = acl
            .iter()
            .filter(|(k, _)| matches!(k.0, 2 | 4 | 8))
            .fold(0, |n, (_, p)| n | p);
        acl.insert((16, BASE), mask);
    }
}
fn base_mode(acl: &Acl, mode: u32) -> u32 {
    let perm = |tag| u32::from(acl.get(&(tag, BASE)).copied().unwrap_or_default());
    (mode & !0o777) | (perm(1) << 6) | (perm(4) << 3) | perm(32)
}
#[cfg(target_os = "linux")]
mod linux {
    use super::{Acl, BASE, Path, invalid, io};
    pub(super) const ACCESS: &str = "system.posix_acl_access";
    pub(super) const DEFAULT: &str = "system.posix_acl_default";
    pub(super) fn read(path: &Path, name: &str) -> io::Result<Option<Acl>> {
        let bytes = match xattr::get_deref(path, name) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::Unsupported => return Ok(None),
            Err(e) => return Err(e),
        };
        let records = bytes
            .strip_prefix(&2u32.to_le_bytes())
            .ok_or_else(|| invalid("invalid ACL version"))?;
        let mut acl = Acl::new();
        let mut chunks = records.chunks_exact(8);
        for record in &mut chunks {
            let &[a, b, c, d, e, f, g, h] = record else {
                return Err(invalid("invalid ACL length"));
            };
            acl.insert(
                (u16::from_le_bytes([a, b]), u32::from_le_bytes([e, f, g, h])),
                u16::from_le_bytes([c, d]),
            );
        }
        if !chunks.remainder().is_empty() {
            return Err(invalid("invalid ACL length"));
        }
        Ok(Some(acl))
    }
    pub(super) fn save(path: &Path, name: &str, acl: &Acl) -> io::Result<()> {
        if acl.keys().any(|k| matches!(k.0, 2 | 8)) && !acl.contains_key(&(16, BASE)) {
            return Err(invalid("extended ACL requires a mask"));
        }
        let mut bytes = 2u32.to_le_bytes().to_vec();
        for (&(tag, id), &perm) in acl {
            bytes.extend(tag.to_le_bytes());
            bytes.extend(perm.to_le_bytes());
            bytes.extend(id.to_le_bytes());
        }
        xattr::set_deref(path, name, &bytes)
    }
    pub(super) fn clear(path: &Path, name: &str) -> io::Result<()> {
        if read(path, name)?.is_some() {
            xattr::remove_deref(path, name)?;
        }
        Ok(())
    }
}
fn apply(path: &Path, args: &Args, changes: &[Change]) -> io::Result<()> {
    let meta = fs::metadata(path)?;
    let mode = meta.mode();
    #[cfg(target_os = "linux")]
    {
        if args.remove_default || args.remove_all {
            if meta.is_dir() {
                linux::clear(path, linux::DEFAULT)?;
            }
            if args.remove_default {
                return Ok(());
            }
        }
        let name = if args.default {
            linux::DEFAULT
        } else {
            linux::ACCESS
        };
        let saved = linux::read(path, name)?;
        if args.remove_all {
            if let Some(mut acl) = saved {
                if let Some(mask) = acl.get(&(16, BASE)).copied()
                    && let Some(group) = acl.get_mut(&(4, BASE))
                {
                    *group &= mask;
                }
                acl.retain(|k, _| matches!(k.0, 1 | 4 | 32));
                linux::save(path, linux::ACCESS, &acl)?;
            }
            return Ok(());
        }
        if args.default && !meta.is_dir() {
            return Err(invalid("default ACL requires a directory"));
        }
        if !args.default
            && saved.is_none()
            && changes.iter().all(|(k, _)| matches!(k.0, 1 | 4 | 32))
        {
            let mut acl = basic(mode);
            update(&mut acl, changes, args.no_mask);
            return fs::set_permissions(path, fs::Permissions::from_mode(base_mode(&acl, mode)));
        }
        let mut acl = if let Some(acl) = saved {
            acl
        } else if args.default {
            let mut base = linux::read(path, linux::ACCESS)?.unwrap_or_else(|| basic(mode));
            base.retain(|k, _| matches!(k.0, 1 | 4 | 32));
            base
        } else {
            basic(mode)
        };
        update(&mut acl, changes, args.no_mask);
        linux::save(path, name, &acl)
    }
    #[cfg(not(target_os = "linux"))]
    {
        if args.default
            || args.remove_default
            || args.remove_all
            || changes.iter().any(|(k, _)| !matches!(k.0, 1 | 4 | 32))
        {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Linux POSIX ACLs are unavailable on this platform",
            ));
        }
        let mut acl = basic(mode);
        update(&mut acl, changes, args.no_mask);
        fs::set_permissions(path, fs::Permissions::from_mode(base_mode(&acl, mode)))
    }
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let changes = parse(&args)?;
        let mut status = ExitCode::SUCCESS;
        for path in &args.paths {
            if let Err(e) = apply(path, &args, &changes) {
                eprintln!("setfacl: {}: {e}", path.display());
                status = ExitCode::FAILURE;
            }
        }
        Ok(status)
    })
}
