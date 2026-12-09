use cli_testing::{TestContext, cli_test};

#[path = "../../../utils/cli-compression/test-support.rs"]
mod support;

#[cfg(target_os = "macos")]
const REFERENCE: &str = "/usr/bin/gzip";
#[cfg(not(target_os = "macos"))]
const REFERENCE: &str = "/usr/bin/gzip";
const UPSTREAM: &[u8] = include_bytes!("inputs/reference.gz");

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::readme(cx, ".gz", REFERENCE)
}

#[cli_test]
fn upstream_interoperability(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::exchange(cx, REFERENCE, UPSTREAM)
}

#[cli_test]
fn file_replacement_and_corruption(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::files(cx, ".gz", false, UPSTREAM)
}
