mod identify;
use clap::Parser;
use cli_schema::Schema;
use identify::{Kind, identify};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::FileTypeExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The file utility has independent metadata, reporting and symlink switches"
)]
struct Args {
    #[arg(long,action=clap::ArgAction::Help,help="Print help")]
    help: Option<bool>,
    #[arg(short = 'b', long, help = "Omit filename prefixes")]
    brief: bool,
    #[arg(short = 'i', long, help = "Print MIME type and encoding")]
    mime: bool,
    #[arg(long, help = "Print the MIME type")]
    mime_type: bool,
    #[arg(long, help = "Print the character encoding")]
    mime_encoding: bool,
    #[arg(
        short = 'L',
        long,
        overrides_with = "no_dereference",
        help = "Inspect a symbolic link's target"
    )]
    dereference: bool,
    #[arg(
        short = 'h',
        long,
        overrides_with = "dereference",
        help = "Describe symbolic links themselves (default)"
    )]
    no_dereference: bool,
    #[arg(short = 'N', long, help = "Do not pad filename prefixes")]
    no_pad: bool,
    #[arg(short = 'E', long, help = "Treat file access errors as failures")]
    error: bool,
    #[arg(
        required = true,
        value_name = "FILE",
        help = "Files to inspect; a dash reads standard input"
    )]
    files: Vec<PathBuf>,
}
fn contents(reader: impl Read) -> io::Result<Kind> {
    let mut data = Vec::new();
    reader.take(262_144).read_to_end(&mut data)?;
    Ok(identify(&data))
}
fn inspect(path: &Path, follow: bool) -> io::Result<Kind> {
    if path.as_os_str() == "-" {
        return contents(io::stdin().lock());
    }
    let meta = if follow {
        fs::metadata(path)?
    } else {
        fs::symlink_metadata(path)?
    };
    let kind = meta.file_type();
    let (desc, mime) = if kind.is_symlink() {
        let target = fs::read_link(path)?;
        let label = if fs::metadata(path).is_ok() {
            "symbolic link to"
        } else {
            "broken symbolic link to"
        };
        return Ok(Kind::new(
            format!("{label} {}", target.display()),
            "inode/symlink",
            "binary",
        ));
    } else if kind.is_dir() {
        ("directory", "inode/directory")
    } else if kind.is_file() {
        return contents(fs::File::open(path)?);
    } else if kind.is_fifo() {
        ("fifo (named pipe)", "inode/fifo")
    } else if kind.is_socket() {
        ("socket", "inode/socket")
    } else if kind.is_char_device() {
        ("character special", "inode/chardevice")
    } else if kind.is_block_device() {
        ("block special", "inode/blockdevice")
    } else {
        ("data", "application/octet-stream")
    };
    Ok(Kind::new(desc, mime, "binary"))
}
fn label(path: &Path) -> &[u8] {
    if path.as_os_str() == "-" {
        b"/dev/stdin"
    } else {
        path.as_os_str().as_encoded_bytes()
    }
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut output = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        let width = args.files.iter().map(|p| label(p).len()).max().unwrap_or(0);
        for path in args.files {
            let kind = match inspect(&path, args.dereference) {
                Ok(k) => k,
                Err(error) => {
                    let err = error.to_string();
                    let message = err.split(" (os error ").next().unwrap_or(&err);
                    if args.error {
                        eprintln!("file: {}: {message}", path.display());
                        status = ExitCode::FAILURE;
                        continue;
                    }
                    Kind::new(
                        format!("cannot open `{}' ({message})", path.display()),
                        "application/octet-stream",
                        "binary",
                    )
                }
            };
            if !args.brief {
                let name = label(&path);
                output.write_all(name)?;
                output.write_all(b": ")?;
                if !args.no_pad {
                    write!(
                        output,
                        "{:padding$}",
                        "",
                        padding = width.saturating_sub(name.len())
                    )?;
                }
            }
            if args.mime || (args.mime_type && args.mime_encoding) {
                writeln!(output, "{}; charset={}", kind.mime, kind.encoding)?;
            } else if args.mime_type {
                writeln!(output, "{}", kind.mime)?;
            } else if args.mime_encoding {
                writeln!(output, "{}", kind.encoding)?;
            } else {
                writeln!(output, "{}", kind.description)?;
            }
        }
        output.flush()?;
        Ok(status)
    })
}
