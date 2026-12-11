use object::{
    elf,
    read::elf::{ElfFile, FileHeader},
};
use std::io::{self, Write};

fn machine(value: elf::Machine) -> String {
    match value {
        elf::EM_NONE => "None",
        elf::EM_386 => "Intel 80386",
        elf::EM_X86_64 => "Advanced Micro Devices X86-64",
        elf::EM_AARCH64 => "AArch64",
        elf::EM_ARM => "ARM",
        elf::EM_RISCV => "RISC-V",
        elf::EM_PPC => "PowerPC",
        elf::EM_PPC64 => "PowerPC64",
        elf::EM_MIPS => "MIPS R3000",
        elf::EM_S390 => "IBM S/390",
        elf::EM_BPF => "Linux BPF",
        elf::EM_LOONGARCH => "LoongArch",
        _ => return format!("<unknown>: 0x{value:x}"),
    }
    .to_owned()
}

fn abi(value: elf::OsAbi) -> String {
    match value {
        elf::ELFOSABI_SYSV => "UNIX - System V",
        elf::ELFOSABI_GNU => "UNIX - GNU",
        elf::ELFOSABI_FREEBSD => "UNIX - FreeBSD",
        elf::ELFOSABI_NETBSD => "UNIX - NetBSD",
        elf::ELFOSABI_OPENBSD => "UNIX - OpenBSD",
        elf::ELFOSABI_SOLARIS => "UNIX - Solaris",
        _ => return format!("<unknown>: {value:x}"),
    }
    .to_owned()
}

pub fn print<Elf: FileHeader>(
    f: &ElfFile<'_, Elf>,
    magic: &[u8],
    out: &mut impl Write,
) -> io::Result<()> {
    let h = f.elf_header();
    let id = h.e_ident();
    let e = f.endian();
    write!(out, "ELF Header:\n  Magic:  ")?;
    for b in magic {
        write!(out, " {b:02x}")?;
    }
    writeln!(out)?;
    let mut field =
        |label: &str, value: &dyn std::fmt::Display| writeln!(out, "  {label:<35}{value}");
    field(
        "Class:",
        &if id.class == elf::ELFCLASS64 {
            "ELF64"
        } else {
            "ELF32"
        },
    )?;
    field(
        "Data:",
        &if id.data == elf::ELFDATA2LSB {
            "2's complement, little endian"
        } else {
            "2's complement, big endian"
        },
    )?;
    field("Version:", &format_args!("{} (current)", id.version))?;
    field("OS/ABI:", &abi(id.os_abi))?;
    field("ABI Version:", &id.abi_version)?;
    let kind = match h.e_type(e) {
        elf::ET_NONE => "NONE (None)",
        elf::ET_REL => "REL (Relocatable file)",
        elf::ET_EXEC => "EXEC (Executable file)",
        elf::ET_DYN => "DYN (Shared object file)",
        elf::ET_CORE => "CORE (Core file)",
        _ => "Unknown",
    };
    field("Type:", &kind)?;
    field("Machine:", &machine(h.e_machine(e)))?;
    field("Version:", &format_args!("{:#x}", h.e_version(e)))?;
    field(
        "Entry point address:",
        &format_args!("{:#x}", Into::<u64>::into(h.e_entry(e))),
    )?;
    field(
        "Start of program headers:",
        &format_args!("{} (bytes into file)", Into::<u64>::into(h.e_phoff(e))),
    )?;
    field(
        "Start of section headers:",
        &format_args!("{} (bytes into file)", Into::<u64>::into(h.e_shoff(e))),
    )?;
    field("Flags:", &format_args!("{:#x}", h.e_flags(e)))?;
    field(
        "Size of this header:",
        &format_args!("{} (bytes)", h.e_ehsize(e)),
    )?;
    field(
        "Size of program headers:",
        &format_args!("{} (bytes)", h.e_phentsize(e)),
    )?;
    field("Number of program headers:", &h.e_phnum(e))?;
    field(
        "Size of section headers:",
        &format_args!("{} (bytes)", h.e_shentsize(e)),
    )?;
    field("Number of section headers:", &h.e_shnum(e))?;
    field("Section header string table index:", &h.e_shstrndx(e))
}
