#![allow(
    clippy::panic_in_result_fn,
    reason = "Assertions verify subprocess contracts; Result propagates setup failures."
)]

use assert_fs::TempDir;
use cli_testing::{Context, Result, cargo_bin_cmd, test_case};
use predicates::prelude::*;
use std::fs;

type TestResult<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

cli_testing::readme_example!(
    0,
    concat!(
        "cli-testing ",
        env!("CARGO_PKG_VERSION"),
        ": offline; authentication not required\n",
        "No suite selected. Use discover --root DIR, then --suite PATH.\n",
    )
);

#[test]
fn usage_and_argument_errors() {
    cargo_bin_cmd!()
        .arg("--help")
        .assert()
        .code(0)
        .stdout(predicate::str::contains("record"))
        .stderr("");
    cargo_bin_cmd!()
        .assert()
        .code(2)
        .stdout("")
        .stderr(predicate::str::contains("--suite"));
}

#[test_case("custom_version")]
fn automatically_runs_after_customization(cx: &mut Context) -> Result<()> {
    cx.env("TZ", "UTC")?;
    cx.workspace()?;
    Ok(())
}

#[test_case("custom_version")]
fn accepts_unit_return(cx: &mut Context) {
    assert!(cx.env("TZ", "UTC").is_ok());
}

#[test_case("custom_version")]
fn allows_early_output_assertions(cx: &mut Context) -> Result<()> {
    assert_eq!(cx.run()?.stdout, b"cli-testing 0.1.0\n");
    assert_eq!(cx.run()?.stdout, b"cli-testing 0.1.0\n");
    Ok(())
}

#[test_case("custom_version")]
#[ignore = "Failure probe executed by attribute_failures_are_native_test_failures"]
fn customization_error(cx: &mut Context) -> Result<()> {
    cx.env("TZ", "UTC")?;
    Err(cli_testing::Error::new("intentional customization error"))
}

#[test_case("custom_version")]
#[ignore = "Failure probe executed by attribute_failures_are_native_test_failures"]
fn customization_panic(cx: &mut Context) {
    assert!(cx.env("TZ", "UTC").is_ok());
    std::panic::resume_unwind(Box::new("intentional customization panic"));
}

#[test_case("unknown_case")]
#[ignore = "Failure probe executed by attribute_failures_are_native_test_failures"]
fn unknown_recipe(cx: &mut Context) {
    assert!(cx.env("TZ", "UTC").is_ok());
}

#[test_case("custom_version")]
#[cfg(any())]
fn excluded_by_cfg(cx: &mut Context) {
    deliberately_unresolved_when_disabled(cx);
}

#[test]
fn attribute_failures_are_native_test_failures() -> TestResult {
    for name in [
        "customization_error",
        "customization_panic",
        "unknown_recipe",
    ] {
        cli_testing::command(std::env::current_exe()?, env!("CARGO_MANIFEST_DIR"))
            .args(["--ignored", "--exact", name])
            .assert()
            .code(101)
            .stdout(predicate::str::contains("1 failed"));
    }
    Ok(())
}

#[cfg(unix)]
fn reference_package(expected: &[u8]) -> TestResult<TempDir> {
    let dir = TempDir::new()?;
    fs::create_dir_all(dir.path().join("tests/inputs"))?;
    fs::create_dir_all(dir.path().join("tests/expected"))?;
    fs::write(dir.path().join("Cargo.toml"), "[package]\nname = 'probe'\n")?;
    fs::write(dir.path().join("tests/inputs/raw"), b"\xff\0\r\nlast")?;
    fs::write(dir.path().join("tests/expected/raw"), expected)?;
    // Inspect the inherited descriptor directly. Concurrent macOS processes can
    // see a different file type when stat looks up /dev/stdin by name.
    fs::write(
        dir.path().join("check-stdin.py"),
        r#"import os
import stat
import sys

expected = {"file": stat.S_ISREG, "pipe": stat.S_ISFIFO}[sys.argv[1]]
sys.exit(not expected(os.fstat(0).st_mode))
"#,
    )?;
    fs::write(
        dir.path().join("tests/cases.toml"),
        format!(
            r#"
schema = 1
binary = "probe"
env = {{ CLI_TESTING_PROBE = "suite" }}
[fixtures]
raw = "raw"
all = "."
[references.shell]
program = "/bin/sh"
platform = "{}"
env = {{ CLI_TESTING_PROBE = "reference" }}
[[cases]]
name = "raw"
args = []
inputs = ["all"]
stdin = {{ mode = "pipe", files = ["raw"] }}
env = {{ CLI_TESTING_PROBE = "case" }}
origin = {{ reference = "shell", args = ["-c", 'python3 check-stdin.py pipe && test "$CLI_TESTING_PROBE" = origin || exit 7; cat; exit 1'], env = {{ CLI_TESTING_PROBE = "origin" }}, exit = 1, reason = "The controlled reference probe checks its stdin and environment and exits 1; the candidate cat exits 0." }}
expect = {{ exit = 0, stdout_file = "raw", stderr = "" }}
[[cases]]
name = "native"
execution = "rust"
args = ["-c", 'python3 check-stdin.py file && test "$CLI_TESTING_PROBE" = reference || exit 8; cat']
stdin = {{ mode = "file", path = "raw" }}
env = {{ CLI_TESTING_PROBE = "case" }}
origin = {{ reference = "shell" }}
expect = {{ exit = 0, stdout_file = "raw", stderr = "" }}
"#,
            std::env::consts::OS
        ),
    )?;
    Ok(dir)
}

#[cfg(unix)]
fn fixture_command(dir: &TempDir) -> cli_testing::Command {
    let mut command = cargo_bin_cmd!();
    command
        .arg("--suite")
        .arg(dir.path().join("tests/cases.toml"));
    command
}

#[test]
#[cfg(unix)]
fn recording_rejects_programs_in_a_symlinked_target() -> TestResult {
    let dir = reference_package(b"old")?;
    let storage = TempDir::new()?;
    let debug = storage.path().join("debug");
    fs::create_dir(&debug)?;
    let probe = debug.join("probe");
    fs::write(&probe, "#!/bin/sh\nexec /bin/sh \"$@\"\n")?;
    fs::set_permissions(&probe, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    let target = dir.path().join("target");
    std::os::unix::fs::symlink(storage.path(), &target)?;
    let catalog = dir.path().join("tests/cases.toml");
    let program = target.join("debug/probe");
    fs::write(
        &catalog,
        fs::read_to_string(&catalog)?.replace("/bin/sh", &program.to_string_lossy()),
    )?;
    let output = dir.path().join("capture");
    fixture_command(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .args(["record", "--output"])
        .arg(&output)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("inside the Cargo build directory"));
    assert!(!output.join("recording.json").exists());
    Ok(())
}

#[test]
#[cfg(unix)]
fn comparison_selects_only_references_for_this_host() -> TestResult {
    let suite = reference_package(b"\xff\0\r\nlast")?;
    let path = suite.path().join("tests/cases.toml");
    let mut recipe = fs::read_to_string(&path)?;
    recipe.push_str(
        r#"
[references.other]
program = "/missing-reference"
platform = "other-os"
[[cases]]
name = "foreign"
args = []
origin = { reference = "other" }
expect = { stdout = "" }
[[cases]]
name = "manual"
args = []
origin = { manual = "Empty stdin produces no output." }
expect = { stdout = "" }
"#,
    );
    fs::write(path, recipe)?;
    fixture_command(&suite)
        .args(["compare", "--host-references", "--candidate", "/bin/cat"])
        .assert()
        .code(0)
        .stdout("raw: reference and candidate agree\n")
        .stderr("");
    Ok(())
}

#[test]
#[cfg(unix)]
fn required_host_comparison_rejects_an_empty_selection() -> TestResult {
    let dir = reference_package(b"")?;
    let path = dir.path().join("tests/cases.toml");
    let host = format!("platform = \"{}\"", std::env::consts::OS);
    fs::write(
        &path,
        fs::read_to_string(&path)?.replace(&host, "platform = \"another-os\""),
    )?;
    let result = fixture_command(&dir)
        .args([
            "--json",
            "compare",
            "--host-references",
            "--require-match",
            "--candidate",
            "/bin/cat",
        ])
        .assert()
        .code(1);
    let response: serde_json::Value = serde_json::from_slice(&result.get_output().stdout)?;
    assert_eq!(
        response
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str),
        Some("no_host_references")
    );
    assert_eq!(
        response.pointer("/data/selection"),
        Some(&serde_json::json!({"selected":0,"matched":0,"skipped":2}))
    );
    Ok(())
}

#[test]
#[cfg(unix)]
fn inspection_and_comparison_expose_ownership_and_reference_differences() -> TestResult {
    let dir = reference_package(b"\xff\0\r\nlast")?;
    fixture_command(&dir)
        .arg("list")
        .assert()
        .code(0)
        .stdout(predicate::str::contains("native [rust]"))
        .stderr("");
    fixture_command(&dir)
        .args(["explain", "raw"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("candidate cat exits 0"))
        .stderr("");
    fixture_command(&dir)
        .arg("validate")
        .assert()
        .code(0)
        .stderr("");
    fixture_command(&dir)
        .args(["compare", "--candidate", "/bin/cat"])
        .assert()
        .code(0)
        .stdout(
            predicate::str::contains("raw: reference and candidate agree").and(
                predicate::str::contains("native: requires native Rust tests"),
            ),
        )
        .stderr("");
    fs::write(dir.path().join("tests/expected/orphan"), b"unused")?;
    fixture_command(&dir)
        .arg("validate")
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("unreferenced expected files"));
    Ok(())
}

#[test]
#[cfg(unix)]
fn recording_preserves_the_reference_applet_name() -> TestResult {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let dir = reference_package(b"old expectation")?;
    let provider = dir.path().join("multicall");
    let applet = dir.path().join("shell-applet");
    fs::write(
        &provider,
        r#"#!/bin/sh
[ "${0##*/}" = shell-applet ] || exit 9
if [ "$1" = --version ]; then echo fixture-1; exit 0; fi
exec /bin/sh "$@"
"#,
    )?;
    fs::set_permissions(&provider, fs::Permissions::from_mode(0o755))?;
    symlink(provider, &applet)?;
    let catalog = dir.path().join("tests/cases.toml");
    let source = fs::read_to_string(&catalog)?.replace(
        r#"program = "/bin/sh""#,
        &format!(
            "program = {:?}\nversion_args = [\"--version\"]",
            applet.display().to_string()
        ),
    );
    fs::write(catalog, source)?;
    let stage = dir.path().join("recorded");
    fixture_command(&dir)
        .args(["record", "--output"])
        .arg(&stage)
        .assert()
        .code(0)
        .stderr("");
    fixture_command(&dir)
        .arg("apply")
        .arg(stage)
        .assert()
        .code(0)
        .stderr("");
    Ok(())
}

#[test]
#[cfg(unix)]
fn recording_stages_raw_bytes_then_explicit_apply_promotes_them() -> TestResult {
    let dir = reference_package(b"old expectation")?;
    let stage = dir.path().join("recorded");
    let forbidden = dir.path().join("tests/recorded");
    fixture_command(&dir)
        .args(["record", "--output"])
        .arg(&forbidden)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("outside"));
    assert!(!forbidden.exists());
    fixture_command(&dir)
        .args(["record", "--output"])
        .arg(&stage)
        .assert()
        .code(0)
        .stderr("");
    assert_eq!(
        fs::read(dir.path().join("tests/expected/raw"))?,
        b"old expectation"
    );
    assert_eq!(fs::read(stage.join("raw.stdout"))?, b"\xff\0\r\nlast");
    assert_eq!(fs::read(stage.join("native.stdout"))?, b"\xff\0\r\nlast");
    let manifest = fs::read_to_string(stage.join("recording.json"))?;
    fixture_command(&dir)
        .args(["record", "--output"])
        .arg(&stage)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("new output directory"));
    assert_eq!(fs::read_to_string(stage.join("recording.json"))?, manifest);
    for field in [
        "sha256",
        "os_release",
        "LC_ALL",
        "inputs/raw",
        "catalog_sha256",
        "exit",
    ] {
        assert!(manifest.contains(field));
    }
    let preview = fixture_command(&dir)
        .args(["--json", "apply"])
        .arg(&stage)
        .arg("--dry-run")
        .assert()
        .code(0)
        .stderr("");
    let preview: serde_json::Value = serde_json::from_slice(&preview.get_output().stdout)?;
    assert_eq!(preview["data"]["dry_run"], true);
    assert_eq!(preview["data"]["changed_files"][0], "expected/raw");
    assert_eq!(
        fs::read(dir.path().join("tests/expected/raw"))?,
        b"old expectation"
    );
    fixture_command(&dir)
        .arg("apply")
        .arg(&stage)
        .assert()
        .code(0)
        .stdout(predicate::str::contains("1 fixture files changed"))
        .stderr("");
    assert_eq!(
        fs::read(dir.path().join("tests/expected/raw"))?,
        b"\xff\0\r\nlast"
    );
    // A changed destination invalidates the old recording, even on a repeated apply.
    fixture_command(&dir)
        .arg("apply")
        .arg(&stage)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("stale recording"));
    Ok(())
}

#[test]
#[cfg(unix)]
fn partial_promotion_reports_the_failed_write_and_requires_a_fresh_recording() -> TestResult {
    use std::os::unix::fs::PermissionsExt;

    let dir = reference_package(b"old")?;
    let blocked = dir.path().join("tests/expected/second");
    fs::write(&blocked, b"old second")?;
    let catalog = dir.path().join("tests/cases.toml");
    fs::write(
        &catalog,
        format!(
            "{}\n{}",
            fs::read_to_string(&catalog)?,
            r#"
[[cases]]
name = "second"
args = []
origin = { reference = "shell", args = ["-c", "printf second"], reason = "Fixed reference output." }
expect = { exit = 0, stdout_file = "second", stderr = "" }
"#,
        ),
    )?;
    let stage = dir.path().join("recorded");
    fixture_command(&dir)
        .args(["record", "--output"])
        .arg(&stage)
        .assert()
        .code(0)
        .stderr("");
    let original_permissions = fs::metadata(&blocked)?.permissions();
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o444))?;
    if fs::OpenOptions::new().write(true).open(&blocked).is_ok() {
        eprintln!("write-denial probe requires an unprivileged user");
        return Ok(());
    }
    fixture_command(&dir)
        .arg("apply")
        .arg(&stage)
        .assert()
        .code(1)
        .stdout("")
        .stderr(
            predicate::str::contains("tests/expected/second")
                .and(predicate::str::contains(
                    r#"already wrote ["expected/raw"]"#,
                ))
                .and(predicate::str::contains("cannot write destination")),
        );
    let first = dir.path().join("tests/expected/raw");
    assert_eq!(fs::read(&first)?, b"\xff\0\r\nlast");
    assert_eq!(fs::read(&blocked)?, b"old second");

    fs::set_permissions(&blocked, original_permissions)?;
    fixture_command(&dir)
        .arg("apply")
        .arg(&stage)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("stale recording"));
    assert_eq!(fs::read(&blocked)?, b"old second");

    let fresh = dir.path().join("fresh");
    fixture_command(&dir)
        .args(["record", "--output"])
        .arg(&fresh)
        .assert()
        .code(0)
        .stderr("");
    fixture_command(&dir)
        .arg("apply")
        .arg(&fresh)
        .assert()
        .code(0)
        .stdout(predicate::str::contains("1 fixture files changed"))
        .stderr("");
    assert_eq!(fs::read(&first)?, b"\xff\0\r\nlast");
    assert_eq!(fs::read(&blocked)?, b"second");
    Ok(())
}

#[test]
#[cfg(unix)]
fn promotion_requires_reference_cases_in_catalog_order() -> TestResult {
    let dir = reference_package(b"old")?;
    let stage = dir.path().join("recorded");
    fixture_command(&dir)
        .args(["record", "--output"])
        .arg(&stage)
        .assert()
        .code(0)
        .stderr("");
    let manifest_path = stage.join("recording.json");
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(&manifest_path)?)?;
    let Some([raw, native]) = manifest["cases"].as_array().map(Vec::as_slice) else {
        return Err("expected two captured cases".into());
    };
    for cases in [
        vec![raw],
        vec![raw, native, native],
        vec![native, raw],
        vec![raw, raw],
    ] {
        let mut invalid = manifest.clone();
        invalid["cases"] = serde_json::to_value(cases)?;
        fs::write(&manifest_path, serde_json::to_vec(&invalid)?)?;
        fixture_command(&dir)
            .arg("apply")
            .arg(&stage)
            .assert()
            .code(1)
            .stdout("")
            .stderr("incomplete recording: reference case set differs from catalog\n");
        assert_eq!(fs::read(dir.path().join("tests/expected/raw"))?, b"old");
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn stale_or_tampered_recordings_leave_expectations_untouched() -> TestResult {
    for changed in [
        "tests/inputs/raw",
        "tests/inputs/new-empty-dir",
        "tests/cases.toml",
        "recorded/raw.stdout",
        "recorded/recording.json",
    ] {
        let dir = reference_package(b"old")?;
        let stage = dir.path().join("recorded");
        fixture_command(&dir)
            .args(["record", "--output"])
            .arg(&stage)
            .assert()
            .code(0);
        let path = dir.path().join(changed);
        if changed.ends_with("new-empty-dir") {
            fs::create_dir(path)?;
        } else if changed.ends_with("cases.toml") {
            fs::write(
                &path,
                format!("{}\n# changed\n", fs::read_to_string(&path)?),
            )?;
        } else if changed.ends_with("recording.json") {
            fs::remove_file(path)?;
        } else {
            fs::write(path, b"changed")?;
        }
        fixture_command(&dir)
            .arg("apply")
            .arg(&stage)
            .arg("--dry-run")
            .assert()
            .code(1);
        fixture_command(&dir)
            .arg("apply")
            .arg(&stage)
            .assert()
            .code(1)
            .stderr(predicate::str::is_empty().not());
        assert_eq!(fs::read(dir.path().join("tests/expected/raw"))?, b"old");
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn failed_references_and_conflicting_shared_writes_never_complete() -> TestResult {
    for script in [
        "cat; exit 7",
        "cat; printf diagnostic >&2; exit 1",
        "printf conflicting; exit 1",
    ] {
        let dir = reference_package(b"old")?;
        let catalog = dir.path().join("tests/cases.toml");
        fs::write(
            &catalog,
            fs::read_to_string(&catalog)?.replace("cat; exit 1", script),
        )?;
        let stage = dir.path().join("recorded");
        fixture_command(&dir)
            .args(["record", "--output"])
            .arg(&stage)
            .assert()
            .code(1)
            .stderr(predicate::str::is_empty().not());
        assert!(!stage.join("recording.json").exists());
        assert_eq!(fs::read(dir.path().join("tests/expected/raw"))?, b"old");
        fixture_command(&dir)
            .arg("apply")
            .arg(&stage)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("incomplete"));
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn shared_fixtures_preserve_expectations_without_recorded_replacements() -> TestResult {
    let raw = b"\xff\0\r\nlast";
    for owner in [
        r#"origin = { manual = "Independently specified stdout." }
expect = { exit = 0, stdout_file = "raw", stderr = "" }"#,
        r#"origin = { manual = "Independently specified stderr." }
expect = { exit = 0, stdout = "", stderr_file = "raw" }"#,
        r#"origin = { reference = "shell", args = ["-c", ":"], stderr = "", reason = "The candidate has a different stderr contract." }
expect = { exit = 0, stdout = "", stderr_file = "raw" }"#,
    ] {
        for expected in [b"old".as_slice(), raw.as_slice()] {
            let dir = reference_package(expected)?;
            let catalog = dir.path().join("tests/cases.toml");
            fs::write(
                &catalog,
                format!(
                    "{}\n[[cases]]\nname = \"protected\"\nargs = []\n{owner}\n",
                    fs::read_to_string(&catalog)?
                ),
            )?;
            let stage = dir.path().join("recorded");
            let mut command = fixture_command(&dir);
            command.args(["record", "--output"]).arg(&stage);
            if expected == raw {
                command.assert().code(0).stderr("");
                fixture_command(&dir)
                    .arg("apply")
                    .arg(&stage)
                    .assert()
                    .code(0)
                    .stdout(predicate::str::contains("0 fixture files changed"))
                    .stderr("");
            } else {
                command.assert().code(1).stderr(predicate::str::contains(
                    "conflicts with preserved expectation",
                ));
                assert!(!stage.join("recording.json").exists());
            }
            assert_eq!(fs::read(dir.path().join("tests/expected/raw"))?, expected);
        }
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn recording_and_apply_reject_a_stale_loaded_catalog() -> TestResult {
    let dir = reference_package(b"old")?;
    let catalog = dir.path().join("tests/cases.toml");
    let original = format!(
        r#"schema = 1
binary = "probe"
[references.shell]
program = "/bin/sh"
platform = "{}"
[[cases]]
name = "inline"
args = []
stdin = {{ mode = "pipe", text = "old" }}
origin = {{ reference = "shell", args = ["-c", "cat"], reason = "Controlled stdin reference." }}
expect = {{ exit = 0, stdout_file = "raw", stderr = "" }}
"#,
        std::env::consts::OS
    );
    fs::write(&catalog, &original)?;
    let loaded = cli_testing::catalog::Suite::load(&catalog)?;
    fs::write(
        &catalog,
        original.replace("text = \"old\"", "text = \"new\""),
    )?;
    let stage = dir.path().join("recorded");
    assert!(
        cli_testing::recording::record(&loaded, &stage)
            .is_err_and(|error| error.to_string().contains("stale catalog"))
    );
    assert!(!stage.exists());

    let current = cli_testing::catalog::Suite::load(&catalog)?;
    cli_testing::recording::record(&current, &stage)?;
    assert!(
        cli_testing::recording::apply(&loaded, &stage)
            .is_err_and(|error| error.to_string().contains("stale catalog"))
    );
    assert_eq!(fs::read(dir.path().join("tests/expected/raw"))?, b"old");
    cli_testing::recording::apply(&current, &stage)?;
    assert_eq!(fs::read(dir.path().join("tests/expected/raw"))?, b"new");
    Ok(())
}
