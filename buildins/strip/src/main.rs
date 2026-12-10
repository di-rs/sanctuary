use clap::{ArgGroup, Parser};
use cli_schema::Schema;
use object::{
    Object, ObjectSection,
    build::elf::{Builder, SectionData},
    elf,
    read::elf::{ElfFile, FileHeader, SectionHeader},
};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

const SHT_LLVM_ADDRSIG: u32 = 0x6fff_4c03;

#[derive(Parser, Schema)]
#[command(version,about,group(ArgGroup::new("mode").args(["strip_debug","strip_all"])))]
struct Args {
    #[arg(
        short = 'g',
        long,
        visible_short_alias = 'S',
        help = "Remove debug sections while retaining ordinary symbols"
    )]
    strip_debug: bool,
    #[arg(
        short = 's',
        long,
        help = "Remove debug data and static symbols (default)"
    )]
    strip_all: bool,
    #[arg(
        short = 'o',
        long,
        value_name = "OUTPUT",
        help = "Write a separate output for one input"
    )]
    output: Option<PathBuf>,
    #[arg(
        required = true,
        value_name = "FILE",
        help = "ELF objects, executables or shared libraries"
    )]
    files: Vec<PathBuf>,
}

fn addrsig_fields<Elf: FileHeader>(file: &ElfFile<'_, Elf>) -> io::Result<Vec<usize>> {
    let endian = file.endian();
    let h = file.elf_header();
    let offset: u64 = h.e_shoff(endian).into();
    let width = u64::from(h.e_shentsize(endian));
    let mut fields = Vec::new();
    for (index, section) in file.elf_section_table().enumerate() {
        if section.sh_type(endian) != SHT_LLVM_ADDRSIG {
            continue;
        }
        let known = file.section_by_index(index).map_err(io::Error::other)?;
        if known.name_bytes().map_err(io::Error::other)? != b".llvm_addrsig"
            || Into::<u64>::into(section.sh_flags(endian)) & u64::from(elf::SHF_ALLOC) != 0
        {
            return Err(io::Error::other("unsupported address-significance section"));
        }
        let field = u64::try_from(index.0)
            .ok()
            .and_then(|i| i.checked_mul(width))
            .and_then(|i| i.checked_add(offset))
            .and_then(|i| i.checked_add(4))
            .and_then(|i| usize::try_from(i).ok())
            .ok_or_else(|| io::Error::other("invalid ELF header offsets"))?;
        fields.push(field);
    }
    Ok(fields)
}

fn rewrite(data: &mut [u8], all: bool) -> io::Result<Vec<u8>> {
    let parsed = object::File::parse(&*data).map_err(io::Error::other)?;
    let fields = match &parsed {
        object::File::Elf32(f) => addrsig_fields(f)?,
        object::File::Elf64(f) => addrsig_fields(f)?,
        _ => return Err(io::Error::other("expected ELF input")),
    };
    let tag = if parsed.is_little_endian() {
        elf::SHT_PROGBITS.to_le_bytes()
    } else {
        elf::SHT_PROGBITS.to_be_bytes()
    };
    for start in fields {
        data.get_mut(start..start.saturating_add(4))
            .ok_or_else(|| io::Error::other("invalid ELF header offsets"))?
            .copy_from_slice(&tag);
    }
    let mut file = Builder::read(&*data).map_err(io::Error::other)?;
    if !file
        .sections
        .iter()
        .any(|s| matches!(s.data, SectionData::SectionString))
    {
        let strings = file.sections.add();
        strings.name = ".shstrtab".into();
        strings.sh_type = elf::SHT_STRTAB;
        strings.sh_addralign = 1;
        strings.data = SectionData::SectionString;
    }
    for sec in &mut file.sections {
        let name = sec.name.as_slice();
        if !sec.is_alloc()
            && (name.starts_with(b".debug")
                || name.starts_with(b".zdebug")
                || name.starts_with(b".stab")
                || name == b".gdb_index"
                || name == b".llvm_addrsig"
                || (all
                    && (matches!(
                        sec.data,
                        SectionData::Symbol
                            | SectionData::SymbolSectionIndex
                            | SectionData::String
                            | SectionData::Relocation(_)
                    ))))
        {
            sec.delete = true;
        }
    }
    loop {
        let dependent: Vec<_> = file
            .sections
            .iter()
            .filter(|sec| {
                [sec.sh_info_section, sec.sh_link_section]
                    .into_iter()
                    .flatten()
                    .any(|id| file.sections.get(id).delete)
            })
            .map(object::build::elf::Section::id)
            .collect();
        if dependent.is_empty() {
            break;
        }
        for id in dependent {
            let sec = file.sections.get_mut(id);
            if sec.is_alloc() {
                return Err(io::Error::other(
                    "a loadable section requires removed metadata",
                ));
            }
            sec.delete = true;
        }
    }
    for sym in &mut file.symbols {
        if all || sym.st_info & 0x0f == elf::STT_FILE {
            sym.delete = true;
        }
    }
    file.delete_orphans();
    let mut output = Vec::new();
    file.write(&mut output).map_err(io::Error::other)?;
    Ok(output)
}

fn strip(input: &Path, dest: &Path, all: bool) -> io::Result<()> {
    let before = fs::symlink_metadata(input)?;
    if !before.is_file() {
        return Err(io::Error::other("expected a regular input file"));
    }
    let mut data = fs::read(input)?;
    let output = rewrite(&mut data, all)?;
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&output)?;
    temp.as_file().set_permissions(fs::Permissions::from_mode(
        before.permissions().mode() & 0o777,
    ))?;
    if input == dest {
        let current = fs::symlink_metadata(input)?;
        if (
            before.dev(),
            before.ino(),
            before.len(),
            before.mtime(),
            before.mtime_nsec(),
        ) != (
            current.dev(),
            current.ino(),
            current.len(),
            current.mtime(),
            current.mtime_nsec(),
        ) {
            return Err(io::Error::other("input changed during stripping"));
        }
    }
    temp.persist(dest)?;
    Ok(())
}

fn run(args: &Args) -> bool {
    if args.output.is_some() && args.files.len() != 1 {
        eprintln!("strip: -o accepts one input");
        return false;
    }
    let mut ok = true;
    for path in &args.files {
        let destination = args.output.as_deref().unwrap_or(path);
        if let Err(error) = strip(path, destination, !args.strip_debug) {
            eprintln!("strip: {}: {error}", path.display());
            ok = false;
        }
    }
    ok
}

fn main() -> ExitCode {
    Args::run(|| {
        if run(&Args::parse()) {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    })
}
