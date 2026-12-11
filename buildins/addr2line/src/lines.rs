use gimli::{Dwarf, EndianSlice, RunTimeEndian};
use object::{Object, ObjectSection, SectionFlags, elf};
use std::{collections::HashMap, ffi::OsStr, io, os::unix::ffi::OsStrExt, path::PathBuf, rc::Rc};

type Bytes<'a> = EndianSlice<'a, RunTimeEndian>;

pub struct Line {
    pub start: u64,
    pub end: u64,
    pub file: Rc<PathBuf>,
    pub number: u64,
}

fn pathname<'a>(
    unit: &gimli::Unit<Bytes<'a>>,
    dwarf: &Dwarf<Bytes<'a>>,
    file: &gimli::FileEntry<Bytes<'a>>,
    header: &gimli::LineProgramHeader<Bytes<'a>>,
) -> io::Result<PathBuf> {
    let mut path = unit.comp_dir.as_ref().map_or_else(PathBuf::new, |p| {
        PathBuf::from(OsStr::from_bytes(p.slice()))
    });
    if let Some(dir) = file.directory(header) {
        let value = dwarf.attr_string(unit, dir).map_err(io::Error::other)?;
        path.push(OsStr::from_bytes(value.slice()));
    }
    let value = dwarf
        .attr_string(unit, file.path_name())
        .map_err(io::Error::other)?;
    path.push(OsStr::from_bytes(value.slice()));
    Ok(path)
}

pub fn read(file: &object::File<'_>) -> io::Result<Vec<Line>> {
    let endian = if file.is_little_endian() {
        RunTimeEndian::Little
    } else {
        RunTimeEndian::Big
    };
    let dwarf = Dwarf::load(|id| {
        let data = if let Some(section) = file.section_by_name(id.name()) {
            if matches!(section.flags(),SectionFlags::Elf { sh_flags, .. } if sh_flags.contains(elf::SHF_COMPRESSED))
            {
                return Err(io::Error::other(
                    "compressed DWARF sections are unsupported",
                ));
            }
            section.data().map_err(io::Error::other)?
        } else {
            &[]
        };
        Ok(EndianSlice::new(data, endian))
    })?;
    let mut output = Vec::new();
    let mut iter = dwarf.units();
    while let Some(header) = iter.next().map_err(io::Error::other)? {
        let unit = dwarf.unit(header).map_err(io::Error::other)?;
        let Some(program) = unit.line_program.clone() else {
            continue;
        };
        let mut paths = HashMap::<u64, Rc<PathBuf>>::new();
        let mut previous: Option<Line> = None;
        let mut rows = program.rows();
        while let Some((header, row)) = rows.next_row().map_err(io::Error::other)? {
            if let Some(mut line) = previous.take()
                && row.address() > line.start
            {
                line.end = row.address();
                output.push(line);
            }
            if row.end_sequence() {
                continue;
            }
            let Some(source) = row.file(header) else {
                continue;
            };
            let path = match paths.entry(row.file_index()) {
                std::collections::hash_map::Entry::Occupied(cached) => Rc::clone(cached.get()),
                std::collections::hash_map::Entry::Vacant(empty) => {
                    Rc::clone(empty.insert(Rc::new(pathname(&unit, &dwarf, source, header)?)))
                }
            };
            previous = Some(Line {
                start: row.address(),
                end: row.address(),
                file: path,
                number: row.line().map_or(0, std::num::NonZeroU64::get),
            });
        }
    }
    output.sort_by_key(|line| line.start);
    Ok(output)
}
