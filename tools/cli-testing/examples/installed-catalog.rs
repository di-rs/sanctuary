use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let Some(binary) = env::var_os("SANCTUARY_CANDIDATE") else {
        eprintln!("SANCTUARY_CANDIDATE must identify the built CLI");
        return ExitCode::FAILURE;
    };
    let Ok(package) = env::current_dir() else {
        eprintln!("Cannot read the fixture directory");
        return ExitCode::FAILURE;
    };
    cli_testing::run_catalog(&cli_testing::TestContext::new(binary, package))
}
