use grep::{find_files, search};
use human_panic::setup_panic;
use log::info;
use std::io::Write;

mod cli;
use crate::cli::{Cli, CliError, get_reader, get_writer};

fn main() -> std::process::ExitCode {
    <Cli as cli_schema::Schema>::run(|| {
        setup_panic!();
        let logging = cli_log::init("grep");
        let cli = match logging.parse::<Cli>() {
            Ok(cli) => cli,
            Err(status) => return status,
        };
        logging.set_stderr_level(cli.verbosity.log_level_filter());
        info!("starting up");

        let status = match run(&cli) {
            Ok(status) => status,
            Err(e) => {
                cli_log::diagnostic!("Error: {e}");
                2
            }
        };
        logging.finish(status)
    })
}

fn run(cli: &Cli) -> Result<i32, CliError> {
    let mut failed = false;
    let mut matched = false;
    let pattern = cli.try_parse_pattern()?;

    let entries = find_files(&cli.files, cli.recursive);
    let multiple_files = entries.len() > 1;

    for entry in entries {
        match entry {
            Ok(entry) => match get_reader(&entry) {
                Ok(reader) => {
                    let mut writer = get_writer(&entry, multiple_files);

                    matched |= search(reader, &mut writer, &pattern, cli.invert, cli.count)?;
                    writer.flush()?;
                }
                Err(e) => {
                    failed = true;
                    cli_log::diagnostic!("Failed to open {}: {e}", entry.display());
                }
            },
            Err(e) => {
                failed = true;
                cli_log::diagnostic!("{e}");
            }
        }
    }
    Ok(if failed { 2 } else { i32::from(!matched) })
}
