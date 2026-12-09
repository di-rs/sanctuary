use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::{OsStr, OsString},
    fs::{self, Metadata},
    io::{self, Write},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each switch mirrors an independently selectable pathname display option"
)]
struct Args {
    #[arg(short = 'm', long, help = "Show symbolic permissions")]
    modes: bool,
    #[arg(short = 'o', long, help = "Show each component's owner and group")]
    owners: bool,
    #[arg(
        short = 'l',
        long,
        help = "Enable modes, owners and vertical alignment"
    )]
    long: bool,
    #[arg(
        short = 'n',
        long,
        help = "Do not expand symbolic links in the listing"
    )]
    nosymlinks: bool,
    #[arg(short = 'v', long, help = "Align permissions and owners vertically")]
    vertical: bool,
    #[arg(
        required = true,
        value_name = "PATH",
        help = "Pathnames to trace in order"
    )]
    paths: Vec<PathBuf>,
}

struct Component {
    name: OsString,
    depth: usize,
    meta: io::Result<Metadata>,
    target: Option<PathBuf>,
    user: String,
    group: String,
}

#[derive(Default)]
struct Trace {
    components: Vec<Component>,
    links: usize,
    failed: bool,
}

impl Trace {
    fn add(&mut self, path: &Path, name: &OsStr, depth: usize, args: &Args) -> Option<PathBuf> {
        let metadata = fs::symlink_metadata(path);
        let mut user = String::new();
        let mut group = String::new();
        let mut target = None;
        if let Ok(meta) = &metadata {
            if args.owners || args.long {
                user = uzers::get_user_by_uid(meta.uid()).map_or_else(
                    || meta.uid().to_string(),
                    |u| u.name().to_string_lossy().into_owned(),
                );
                group = uzers::get_group_by_gid(meta.gid()).map_or_else(
                    || meta.gid().to_string(),
                    |g| g.name().to_string_lossy().into_owned(),
                );
            }
            if meta.is_symlink() {
                target = fs::read_link(path).ok();
            }
        } else {
            self.failed = true;
        }
        self.components.push(Component {
            name: name.to_owned(),
            depth,
            meta: metadata,
            target: target.clone(),
            user,
            group,
        });
        target
    }

    fn resolve(&mut self, base: &Path, path: &Path, depth: usize, args: &Args) {
        let mut current = base.to_owned();
        if path.is_absolute() {
            current = PathBuf::from("/");
            self.add(&current, OsStr::new("/"), depth, args);
        }
        for bytes in path
            .as_os_str()
            .as_bytes()
            .split(|&byte| byte == b'/')
            .filter(|part| !part.is_empty())
        {
            let name = OsStr::from_bytes(bytes);
            let previous = current.clone();
            current.push(name);
            if let Some(target) = self.add(&current, name, depth, args)
                && !args.nosymlinks
            {
                self.links = self.links.saturating_add(1);
                if self.links > 40 {
                    self.failed = true;
                    break;
                }
                self.resolve(&previous, &target, depth.saturating_add(1), args);
            }
            if self.failed {
                break;
            }
        }
    }

    fn write(&self, output: &mut impl Write, path: &Path, args: &Args) -> io::Result<()> {
        output.write_all(b"f: ")?;
        output.write_all(path.as_os_str().as_encoded_bytes())?;
        output.write_all(b"\n")?;
        let vertical = args.vertical || args.long;
        let modes = args.modes || args.long;
        let owners = args.owners || args.long;
        let user_width = self
            .components
            .iter()
            .map(|c| c.user.len())
            .max()
            .unwrap_or(0);
        let group_width = self
            .components
            .iter()
            .map(|c| c.group.len())
            .max()
            .unwrap_or(0);
        for item in &self.components {
            let indent = item.depth.saturating_mul(2);
            let meta = match &item.meta {
                Ok(m) => m,
                Err(error) => {
                    let blanks = indent
                        .saturating_add(2)
                        .saturating_add(usize::from(!vertical))
                        .saturating_add(if modes { 9 } else { 0 })
                        .saturating_add(if owners {
                            user_width.saturating_add(group_width).saturating_add(2)
                        } else {
                            0
                        });
                    write!(output, "{:blanks$} ", "")?;
                    output.write_all(item.name.as_encoded_bytes())?;
                    let text = error.to_string();
                    writeln!(
                        output,
                        " - {}",
                        text.split(" (os error ").next().unwrap_or(&text)
                    )?;
                    break;
                }
            };
            if !vertical {
                write!(output, "{:indent$} ", "")?;
            }
            if modes {
                output.write_all(cli_mode::display::permissions(meta).as_bytes())?;
            } else {
                write!(output, "{}", cli_mode::display::type_info(meta).0)?;
            }
            if owners {
                write!(
                    output,
                    " {:user_width$} {:group_width$}",
                    item.user, item.group
                )?;
            }
            if vertical {
                write!(output, "{:indent$}", "")?;
            }
            output.write_all(b" ")?;
            output.write_all(item.name.as_encoded_bytes())?;
            if let Some(target) = &item.target {
                output.write_all(b" -> ")?;
                output.write_all(target.as_os_str().as_encoded_bytes())?;
            }
            output.write_all(b"\n")?;
        }
        Ok(())
    }
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut output = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        for path in &args.paths {
            let mut trace = Trace::default();
            trace.resolve(Path::new(""), path, 0, &args);
            trace.write(&mut output, path, &args)?;
            if trace.failed {
                status = ExitCode::FAILURE;
            }
        }
        output.flush()?;
        Ok(status)
    })
}
