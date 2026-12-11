#![doc = include_str!("../README.md")]

use clap::Args;
use nix::{
    dir::Dir,
    fcntl::{AT_FDCWD, AtFlags, OFlag},
    sys::stat::{Mode, SFlag, fstatat},
    unistd::{Gid, Uid, fchown, fchownat},
};
use std::{
    ffi::OsStr,
    fs, io,
    os::{
        fd::AsFd,
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
    path::{Path, PathBuf},
    process::ExitCode,
    rc::Rc,
};

#[derive(Clone, Copy)]
pub enum Kind {
    User,
    Group,
}

#[derive(Args)]
pub struct Options {
    #[arg(
        short = 'R',
        long,
        help = "Change directory trees without traversing symbolic links"
    )]
    recursive: bool,
    #[arg(short = 'h', long, help = "Change a symbolic link itself")]
    no_dereference: bool,
    #[arg(
        short = 'f',
        long,
        visible_alias = "quiet",
        help = "Suppress file diagnostics"
    )]
    silent: bool,
    #[arg(long, value_name = "FILE", help = "Use the ownership of FILE")]
    reference: Option<PathBuf>,
    #[arg(long,action=clap::ArgAction::Help,help="Print help")]
    help: Option<bool>,
    #[arg(
        required = true,
        value_name = "OPERAND",
        help = "Ownership specification and file paths, or paths with --reference"
    )]
    operands: Vec<PathBuf>,
}

#[derive(Clone, Copy)]
struct Owner {
    uid: Option<Uid>,
    gid: Option<Gid>,
}

fn numeric(name: &OsStr) -> Option<u32> {
    let raw = name.to_str()?;
    let number = raw.strip_prefix('+').unwrap_or(raw).parse::<u32>().ok()?;
    (number != u32::MAX).then_some(number)
}

fn group(name: &OsStr) -> io::Result<Gid> {
    let gid = uzers::get_group_by_name(name)
        .map(|entry| entry.gid())
        .or_else(|| numeric(name));
    gid.map(Gid::from_raw)
        .ok_or_else(|| io::Error::other(format!("invalid group: {}", name.display())))
}

fn parse(spec: &OsStr, kind: Kind) -> io::Result<Owner> {
    if matches!(kind, Kind::Group) {
        return Ok(Owner {
            uid: None,
            gid: Some(group(spec)?),
        });
    }
    let mut fields = spec.as_bytes().splitn(2, |b| *b == b':');
    let name = OsStr::from_bytes(fields.next().unwrap_or_default());
    let group_field = fields.next().map(OsStr::from_bytes);
    let user = (!name.is_empty())
        .then(|| uzers::get_user_by_name(name))
        .flatten();
    let uid = if name.is_empty() {
        None
    } else {
        let id = user
            .as_ref()
            .map(uzers::User::uid)
            .or_else(|| numeric(name))
            .ok_or_else(|| io::Error::other(format!("invalid user: {}", name.display())))?;
        Some(Uid::from_raw(id))
    };
    let gid = match group_field {
        None => None,
        Some(text) if !text.is_empty() => Some(group(text)?),
        Some(_) if uid.is_none() => None,
        Some(_) => {
            let login = user
                .or_else(|| uid.and_then(|i| uzers::get_user_by_uid(i.as_raw())))
                .ok_or_else(|| io::Error::other("user has no login group"))?;
            Some(Gid::from_raw(login.primary_group_id()))
        }
    };
    if uid.is_none() && group_field.is_none() {
        return Err(io::Error::other("empty owner"));
    }
    Ok(Owner { uid, gid })
}

enum Action {
    Visit {
        parent: Option<Rc<Dir>>,
        name: PathBuf,
        display: PathBuf,
    },
    Finish(Rc<Dir>, PathBuf),
}

impl Action {
    fn path(&self) -> &Path {
        match self {
            Self::Visit { display, .. } | Self::Finish(_, display) => display,
        }
    }

    fn apply(&self, owner: Owner, options: &Options, tasks: &mut Vec<Self>) -> io::Result<()> {
        let (parent, name, display) = match self {
            Self::Visit {
                parent,
                name,
                display,
            } => (parent, name, display),
            Self::Finish(directory, _) => {
                return fchown(directory.as_fd(), owner.uid, owner.gid).map_err(Into::into);
            }
        };
        let fd = parent.as_ref().map_or(AT_FDCWD, |d| d.as_fd());
        let flags = if options.no_dereference || options.recursive {
            AtFlags::AT_SYMLINK_NOFOLLOW
        } else {
            AtFlags::empty()
        };
        if options.recursive
            && SFlag::from_bits_truncate(fstatat(fd, name, flags)?.st_mode) == SFlag::S_IFDIR
        {
            let mut dir = Dir::openat(
                fd,
                name,
                OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
                Mode::empty(),
            )?;
            let mut children = Vec::new();
            for e in dir.iter() {
                let e = e?;
                let value = e.file_name().to_bytes();
                if !matches!(value, b"." | b"..") {
                    children.push(PathBuf::from(OsStr::from_bytes(value)));
                }
            }
            let dir = Rc::new(dir);
            tasks.push(Self::Finish(Rc::clone(&dir), display.clone()));
            tasks.extend(children.into_iter().rev().map(|name| Self::Visit {
                parent: Some(Rc::clone(&dir)),
                display: display.join(&name),
                name,
            }));
        } else {
            fchownat(fd, name, owner.uid, owner.gid, flags)?;
        }
        Ok(())
    }
}

impl Options {
    fn targets(&self, kind: Kind) -> io::Result<(Owner, &[PathBuf])> {
        if let Some(path) = &self.reference {
            let m = fs::metadata(path)?;
            return Ok((
                Owner {
                    uid: matches!(kind, Kind::User).then(|| Uid::from_raw(m.uid())),
                    gid: Some(Gid::from_raw(m.gid())),
                },
                &self.operands,
            ));
        }
        let (spec, paths) = self
            .operands
            .split_first()
            .ok_or_else(|| io::Error::other("missing ownership and file operands"))?;
        if paths.is_empty() {
            return Err(io::Error::other("missing file operand"));
        }
        Ok((parse(spec.as_os_str(), kind)?, paths))
    }

    pub fn execute(&self, kind: Kind) -> ExitCode {
        let command = match kind {
            Kind::User => "chown",
            Kind::Group => "chgrp",
        };
        let (owner, paths) = match self.targets(kind) {
            Ok(value) => value,
            Err(e) => {
                eprintln!("{command}: {e}");
                return ExitCode::FAILURE;
            }
        };
        let mut status = ExitCode::SUCCESS;
        for path in paths {
            let mut stack = vec![Action::Visit {
                parent: None,
                name: path.clone(),
                display: path.clone(),
            }];
            while let Some(action) = stack.pop() {
                if let Err(e) = action.apply(owner, self, &mut stack) {
                    if !self.silent {
                        eprintln!("{command}: {}: {e}", action.path().display());
                    }
                    status = ExitCode::FAILURE;
                }
            }
        }
        status
    }
}
