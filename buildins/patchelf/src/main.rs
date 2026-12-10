use clap::{ArgGroup, Parser};
use cli_schema::Schema;
use object::{
    elf,
    read::elf::{Dyn, ElfFile, FileHeader, ProgramHeader},
};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version,about,group(ArgGroup::new("action").required(true).args(["print_needed","print_interpreter","print_rpath","print_soname","remove_rpath"])))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag selects a distinct patchelf operation"
)]
struct Args {
    #[arg(long, help = "Print shared libraries in dependency order")]
    print_needed: bool,
    #[arg(long, help = "Print the ELF program interpreter")]
    print_interpreter: bool,
    #[arg(long, help = "Print the embedded runtime search path")]
    print_rpath: bool,
    #[arg(long, help = "Print the shared object name")]
    print_soname: bool,
    #[arg(long, help = "Remove embedded DT_RPATH and DT_RUNPATH entries")]
    remove_rpath: bool,
    #[arg(
        long,
        value_name = "OUT",
        requires = "remove_rpath",
        help = "Write the modified ELF file to a separate path"
    )]
    output: Option<PathBuf>,
    #[arg(value_name = "FILE", help = "ELF executable or shared object")]
    file: PathBuf,
}

struct Edit {
    offset: usize,
    record: usize,
    keep: Vec<bool>,
}

impl Edit {
    fn apply(&self, bytes: &mut [u8]) -> io::Result<()> {
        let len = self
            .record
            .checked_mul(self.keep.len())
            .and_then(|n| n.checked_add(self.record))
            .ok_or_else(|| io::Error::other("dynamic table is too large"))?;
        let table = bytes
            .get_mut(self.offset..)
            .and_then(|s| s.get_mut(..len))
            .ok_or_else(|| io::Error::other("invalid dynamic table bounds"))?;
        let mut at = 0usize;
        for (idx, keep) in self.keep.iter().enumerate() {
            let start = idx.saturating_mul(self.record);
            if *keep {
                table.copy_within(start..start.saturating_add(self.record), at);
                at = at.saturating_add(self.record);
            }
        }
        table
            .get_mut(at..)
            .ok_or_else(|| io::Error::other("invalid dynamic table tail"))?
            .fill(0);
        Ok(())
    }
}

fn line(out: &mut impl Write, data: &[u8]) -> io::Result<()> {
    out.write_all(data)?;
    out.write_all(b"\n")
}

fn inspect<Elf: FileHeader>(
    file: &ElfFile<'_, Elf>,
    bytes: &[u8],
    args: &Args,
    out: &mut impl Write,
) -> io::Result<Option<Edit>> {
    let endian = file.endian();
    let headers = file.elf_program_headers();
    if args.print_interpreter {
        for header in headers {
            if let Some(value) = header
                .interpreter(endian, bytes)
                .map_err(io::Error::other)?
            {
                line(out, value)?;
                return Ok(None);
            }
        }
        return Err(io::Error::other("ELF file has no program interpreter"));
    }
    let segment = headers
        .iter()
        .find(|h| h.p_type(endian) == elf::PT_DYNAMIC)
        .ok_or_else(|| io::Error::other("ELF file has no dynamic segment"))?;
    let entries = segment
        .dynamic(endian, bytes)
        .map_err(io::Error::other)?
        .ok_or_else(|| io::Error::other("missing ELF dynamic table"))?;
    let end = entries
        .iter()
        .position(|record| record.d_tag(endian).into() == u64::from(elf::DT_NULL))
        .ok_or_else(|| io::Error::other("unterminated dynamic table"))?;
    let entries = entries
        .get(..end)
        .ok_or_else(|| io::Error::other("invalid dynamic entries"))?;
    let tag = |entry: &Elf::Dyn| Into::<u64>::into(entry.d_tag(endian));
    let value = |key: u32| {
        entries
            .iter()
            .find(|entry| tag(entry) == u64::from(key))
            .map(|entry| Into::<u64>::into(entry.d_val(endian)))
    };
    if args.remove_rpath {
        let keep = entries
            .iter()
            .map(|entry| {
                tag(entry) != u64::from(elf::DT_RUNPATH) && tag(entry) != u64::from(elf::DT_RPATH)
            })
            .collect::<Vec<_>>();
        if keep.iter().all(|flag| *flag) {
            return Ok(None);
        }
        return Ok(Some(Edit {
            offset: usize::try_from(Into::<u64>::into(segment.p_offset(endian)))
                .map_err(io::Error::other)?,
            record: std::mem::size_of::<Elf::Dyn>(),
            keep,
        }));
    }
    let addr =
        value(elf::DT_STRTAB).ok_or_else(|| io::Error::other("ELF has no dynamic string table"))?;
    let size = value(elf::DT_STRSZ)
        .ok_or_else(|| io::Error::other("ELF has no dynamic string table length"))?;
    let mut table = None;
    for header in headers.iter().filter(|h| h.p_type(endian) == elf::PT_LOAD) {
        if let Some(data) = header
            .data_range(endian, bytes, addr, size)
            .map_err(|()| io::Error::other("invalid load segment"))?
        {
            table = Some(data);
            break;
        }
    }
    let table =
        table.ok_or_else(|| io::Error::other("dynamic strings lie outside loadable data"))?;
    let text = |offset: u64| -> io::Result<&[u8]> {
        let start = usize::try_from(offset).map_err(io::Error::other)?;
        let suffix = table
            .get(start..)
            .ok_or_else(|| io::Error::other("invalid dynamic string offset"))?;
        let end = suffix
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| io::Error::other("unterminated dynamic string"))?;
        suffix
            .get(..end)
            .ok_or_else(|| io::Error::other("invalid dynamic string"))
    };
    if args.print_needed {
        for entry in entries
            .iter()
            .filter(|v| tag(v) == u64::from(elf::DT_NEEDED))
        {
            line(out, text(entry.d_val(endian).into())?)?;
        }
    } else {
        let selected = if args.print_soname {
            value(elf::DT_SONAME)
        } else {
            value(elf::DT_RUNPATH).or_else(|| value(elf::DT_RPATH))
        };
        line(out, selected.map(text).transpose()?.unwrap_or_default())?;
    }
    Ok(None)
}

fn run(args: &Args) -> io::Result<()> {
    let meta = fs::symlink_metadata(&args.file)?;
    if args.remove_rpath && !meta.is_file() {
        return Err(io::Error::other("expected regular input file"));
    }
    let mut data = fs::read(&args.file)?;
    let file = object::File::parse(data.as_slice()).map_err(io::Error::other)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let edit = match &file {
        object::File::Elf32(f) => inspect(f, &data, args, &mut out)?,
        object::File::Elf64(f) => inspect(f, &data, args, &mut out)?,
        _ => return Err(io::Error::other("expected ELF input")),
    };
    out.flush()?;
    if !args.remove_rpath || (edit.is_none() && args.output.is_none()) {
        return Ok(());
    }
    if let Some(update) = edit {
        update.apply(&mut data)?;
    }
    let dest = args.output.as_deref().unwrap_or(&args.file);
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(&data)?;
    tmp.as_file().set_permissions(fs::Permissions::from_mode(
        meta.permissions().mode() & 0o777,
    ))?;
    if dest == args.file {
        let current = fs::symlink_metadata(&args.file)?;
        if (
            current.dev(),
            current.ino(),
            current.len(),
            current.mtime(),
            current.mtime_nsec(),
        ) != (
            meta.dev(),
            meta.ino(),
            meta.len(),
            meta.mtime(),
            meta.mtime_nsec(),
        ) {
            return Err(io::Error::other("input changed during modification"));
        }
    }
    tmp.persist(dest)?;
    Ok(())
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("patchelf: {error}");
            ExitCode::FAILURE
        }
    })
}
