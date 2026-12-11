use clap::Parser;
use cli_schema::Schema;
use object::{
    Object, ObjectSection, SectionFlags, elf,
    read::elf::{ElfFile, FileHeader, ProgramHeader},
};
use std::{
    fs,
    io::{self, Seek, SeekFrom, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short='O', long,value_parser=["binary"],help="Write a flat binary image")]
    output_target: Option<String>,
    #[arg(
        short = 'j',
        long,
        value_name = "NAME",
        requires = "output_target",
        help = "Include this exact section in the binary image"
    )]
    only_section: Vec<String>,
    #[arg(long,value_name="NAME=FILE",conflicts_with_all=["output_target","output"],help="Copy one named section to FILE")]
    dump_section: Option<String>,
    #[arg(long, help = "Replace an existing output file after a successful copy")]
    force: bool,
    #[arg(value_name = "INPUT", help = "ELF file to read")]
    input: PathBuf,
    #[arg(
        value_name = "OUTPUT",
        required_unless_present = "dump_section",
        help = "Destination for the ELF copy or binary image"
    )]
    output: Option<PathBuf>,
}

fn load_address<Elf: FileHeader>(
    file: &ElfFile<'_, Elf>,
    address: u64,
    size: u64,
) -> io::Result<u64> {
    let endian = file.endian();
    for seg in file.elf_program_headers() {
        if seg.p_type(endian) != elf::PT_LOAD {
            continue;
        }
        let base = seg.p_vaddr(endian).into();
        let Some(delta) = address.checked_sub(base) else {
            continue;
        };
        if delta
            .checked_add(size)
            .is_some_and(|end| end <= seg.p_memsz(endian).into())
        {
            return Into::<u64>::into(seg.p_paddr(endian))
                .checked_add(delta)
                .ok_or_else(|| io::Error::other("ELF load address overflow"));
        }
    }
    Ok(address)
}

fn binary(obj: &object::File<'_>, sections: &[String], out: &mut fs::File) -> io::Result<()> {
    let mut segments = Vec::new();
    let mut matched = vec![false; sections.len()];
    for section in obj.sections() {
        let mut selected = sections.is_empty();
        if !selected {
            let name = section.name().map_err(io::Error::other)?;
            for (requested, found) in sections.iter().zip(&mut matched) {
                if requested == name {
                    *found = true;
                    selected = true;
                }
            }
        }
        if !selected {
            continue;
        }
        if sections.is_empty()
            && !matches!(section.flags(),SectionFlags::Elf { sh_flags, .. } if sh_flags.contains(elf::SHF_ALLOC))
        {
            continue;
        }
        if section.file_range().is_none() {
            continue;
        }
        let bytes = section.data().map_err(io::Error::other)?;
        if bytes.is_empty() {
            continue;
        }
        let size = u64::try_from(bytes.len()).map_err(io::Error::other)?;
        let address = match obj {
            object::File::Elf32(file) => load_address(file, section.address(), size)?,
            object::File::Elf64(file) => load_address(file, section.address(), size)?,
            _ => return Err(io::Error::other("expected ELF input")),
        };
        segments.push((address, bytes));
    }
    if let Some((name, _)) = sections.iter().zip(matched).find(|(_, found)| !*found) {
        return Err(io::Error::other(format!("{name}: section not found")));
    }
    segments.sort_by_key(|(address, _)| *address);
    let Some(&(base, _)) = segments.first() else {
        return Ok(());
    };
    let mut next = base;
    for (address, bytes) in segments {
        if address < next {
            return Err(io::Error::other(
                "overlapping ELF sections; select one section using -j",
            ));
        }
        out.seek(SeekFrom::Start(address.saturating_sub(base)))?;
        out.write_all(bytes)?;
        next = address
            .checked_add(u64::try_from(bytes.len()).map_err(io::Error::other)?)
            .ok_or_else(|| io::Error::other("binary image size overflow"))?;
    }
    Ok(())
}

fn run(args: &Args) -> io::Result<()> {
    let data = fs::read(&args.input)?;
    let obj = object::File::parse(data.as_slice()).map_err(io::Error::other)?;
    let dump = args
        .dump_section
        .as_ref()
        .map(|pair| {
            pair.split_once('=')
                .filter(|(name, path)| !name.is_empty() && !path.is_empty())
                .ok_or_else(|| io::Error::other("expected NAME=FILE"))
        })
        .transpose()?;
    let dest = dump
        .map(|(_, path)| Path::new(path))
        .or(args.output.as_deref())
        .ok_or_else(|| io::Error::other("expected an output file"))?;
    let input_meta = fs::metadata(&args.input)?;
    if fs::metadata(dest)
        .is_ok_and(|target| (target.dev(), target.ino()) == (input_meta.dev(), input_meta.ino()))
    {
        return Err(io::Error::other("output path resolves to the input"));
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut out = tempfile::NamedTempFile::new_in(parent)?;
    if let Some((name, _)) = dump {
        let section = obj
            .section_by_name(name)
            .ok_or_else(|| io::Error::other(format!("{name}: section not found")))?;
        out.write_all(section.data().map_err(io::Error::other)?)?;
    } else if args.output_target.is_some() {
        binary(&obj, &args.only_section, out.as_file_mut())?;
    } else {
        out.write_all(&data)?;
        out.as_file().set_permissions(fs::Permissions::from_mode(
            input_meta.permissions().mode() & 0o777,
        ))?;
    }
    out.flush()?;
    if args.force {
        out.persist(dest)?;
    } else {
        out.persist_noclobber(dest)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("objcopy: {error}");
            ExitCode::FAILURE
        }
    })
}
