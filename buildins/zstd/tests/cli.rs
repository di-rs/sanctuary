use cli_testing::{TestContext, cli_test};

#[path = "../../../utils/cli-compression/test-support.rs"]
mod support;

#[cfg(target_os = "macos")]
const REFERENCE: &str = "/opt/homebrew/bin/zstd";
#[cfg(not(target_os = "macos"))]
const REFERENCE: &str = "/usr/bin/zstd";
const UPSTREAM: &[u8] = include_bytes!("inputs/reference.zst");

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::readme(cx, ".zst", REFERENCE)
}

#[cli_test]
fn upstream_interoperability(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::exchange(cx, REFERENCE, UPSTREAM)
}

#[cli_test]
fn file_replacement_and_corruption(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::files(cx, ".zst", true, UPSTREAM)
}

#[cfg(target_os = "linux")]
#[cli_test]
fn named_outputs_preserve_access_acls(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::access_acls(cx, ".zst")
}
