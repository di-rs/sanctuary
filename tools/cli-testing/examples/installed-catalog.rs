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
    let cx = cli_testing::TestContext::new(binary, package);
    if env::args().nth(1).as_deref() == Some("--coverage-counts") {
        let suite = match cx.suite() {
            Ok(suite) => suite,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        let metadata = suite.metadata_check_count();
        let rust = suite
            .cases
            .iter()
            .filter(|case| case.execution == cli_testing::catalog::Execution::Rust)
            .count();
        let behavioral = suite
            .cases
            .len()
            .saturating_sub(metadata)
            .saturating_sub(rust);
        println!("{behavioral} {metadata} {rust}");
        return ExitCode::SUCCESS;
    }
    cli_testing::run_catalog(&cx)
}
