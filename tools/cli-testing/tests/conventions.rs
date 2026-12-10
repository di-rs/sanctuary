#![cfg(unix)]
#![allow(
    clippy::panic_in_result_fn,
    reason = "Assertions verify catalog contracts; Result propagates fixture setup errors."
)]
use assert_fs::{TempDir, prelude::*};
use cli_testing::{TestContext, catalog::Suite, recording};
use std::fs;

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

const RECIPE: &str = r#"schema = 1
binary = "sample"
reference = "cat"
[fixtures]
text = "data.bin"
[references.cat]
program = "/bin/cat"
platform = "PLATFORM"
[[cases]]
name = "copy"
args = [{ fixture = "text" }]
expect = { exit = 0 }
[[cases]]
name = "pipe"
args = []
stdin = { mode = "pipe", files = ["text", "text"] }
expect = { exit = 0, stdout_file = "twice.out" }
[[cases]]
name = "file"
args = []
stdin = { mode = "file", path = "text" }
expect = { exit = 0, stdout_file = "copy.out" }
"#;

fn setup(root: &TempDir, recipe: &str, inputs: &str, expected: &str) -> Result {
    root.child("Cargo.toml")
        .write_str("[package]\nname = 'sample'\n")?;
    root.child("tests/cases.toml")
        .write_str(&recipe.replace("PLATFORM", std::env::consts::OS))?;
    root.child(format!("tests/{inputs}/data.bin"))
        .write_binary(b"a\0\xff")?;
    root.child(format!("tests/{expected}/copy.out"))
        .write_binary(b"a\0\xff")?;
    root.child(format!("tests/{expected}/twice.out"))
        .write_binary(b"a\0\xffa\0\xff")?;
    Ok(())
}

#[test]
fn aliases_defaults_and_rename_preserve_execution_and_recording() -> Result {
    let root = TempDir::new()?;
    setup(&root, RECIPE, "inputs", "expected")?;
    let path = root.path().join("tests/cases.toml");
    let suite = Suite::load(&path)?;
    assert_eq!(
        suite.unreferenced_expected()?,
        Vec::<std::path::PathBuf>::new()
    );
    for case in ["copy", "pipe", "file"] {
        TestContext::new("/bin/cat", root.path())
            .case(case)?
            .check()?;
    }
    assert_eq!(
        suite.case("copy")?.inputs,
        [std::path::PathBuf::from("inputs/data.bin")]
    );
    let stage = TempDir::new()?;
    let destination = stage.path().join("capture");
    recording::record(&suite, &destination)?;
    assert_eq!(
        recording::preview(&suite, &destination)?,
        Vec::<std::path::PathBuf>::new()
    );
    fs::rename(
        root.path().join("tests/inputs/data.bin"),
        root.path().join("tests/inputs/renamed.bin"),
    )?;
    root.child("tests/cases.toml").write_str(
        &RECIPE
            .replace("data.bin", "renamed.bin")
            .replace("PLATFORM", std::env::consts::OS),
    )?;
    let renamed = Suite::load(&path)?;
    assert!(recording::preview(&renamed, &destination).is_err());
    for case in ["copy", "pipe", "file"] {
        TestContext::new("/bin/cat", root.path())
            .case(case)?
            .check()?;
    }
    Ok(())
}

#[test]
fn reference_receives_its_invoked_name() -> Result {
    let root = TempDir::new()?;
    for alias in ["sh", "first-shell", "second-shell"] {
        let path = root.path().join(alias);
        std::os::unix::fs::symlink("/bin/sh", &path)?;
        let recipe = RECIPE
            .replace("/bin/cat", path.to_str().ok_or("non-UTF8 test path")?)
            .replace("args = []", r#"args = ["-c", 'printf %s "$0"']"#);
        setup(&root, &recipe, "inputs", "expected")?;
        let suite = Suite::load(root.path().join("tests/cases.toml"))?;
        let captured = cli_testing::reference::run(&suite, suite.case("pipe")?)?;
        assert_eq!(captured.output.stdout, alias.as_bytes());
        assert_eq!(captured.identity.program, fs::canonicalize("/bin/sh")?);
        assert_eq!(serde_json::to_value(captured.identity)?["argv0"], alias);
    }
    Ok(())
}

#[test]
fn promotion_rejects_captures_without_an_invocation_name() -> Result {
    let root = TempDir::new()?;
    setup(&root, RECIPE, "inputs", "expected")?;
    let suite = Suite::load(root.path().join("tests/cases.toml"))?;
    let stage = TempDir::new()?;
    let destination = stage.path().join("capture");
    recording::record(&suite, &destination)?;
    let manifest = destination.join("recording.json");
    let mut capture: serde_json::Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    let identity = capture
        .pointer_mut("/cases/0/identity")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or("missing recorded reference")?;
    identity.remove("argv0");
    fs::write(manifest, serde_json::to_vec(&capture)?)?;
    assert!(
        recording::preview(&suite, &destination)
            .is_err_and(|error| error.to_string().contains("invocation"))
    );
    Ok(())
}

#[test]
fn matching_names_allow_system_references_and_reject_identical_candidates() -> Result {
    let root = TempDir::new()?;
    setup(
        &root,
        &RECIPE.replace("sample", "cat"),
        "inputs",
        "expected",
    )?;
    root.child("Cargo.toml")
        .write_str("[package]\nname = 'cat'\n")?;
    let suite = Suite::load(root.path().join("tests/cases.toml"))?;
    let case = suite.case("pipe")?;
    assert_eq!(
        cli_testing::reference::run(&suite, case)?.output.stdout,
        b"a\0\xffa\0\xff"
    );
    let copy = root.path().join("cat");
    fs::copy("/bin/cat", &copy)?;
    assert!(
        cli_testing::reference::compare(&suite, case, &copy)
            .is_err_and(|error| error.to_string().contains("independent"))
    );
    let build = root.child("target/debug");
    build.create_dir_all()?;
    let executable = build.path().join("cat");
    fs::copy("/bin/cat", &executable)?;
    let path = suite.path();
    fs::write(
        &path,
        fs::read_to_string(&path)?.replace("/bin/cat", &executable.to_string_lossy()),
    )?;
    let suite = Suite::load(path)?;
    assert!(
        cli_testing::reference::run(&suite, suite.case("pipe")?)
            .is_err_and(|error| error.to_string().contains("build directory"))
    );
    Ok(())
}

#[test]
fn directory_overrides_reach_runtime_helpers_and_promotion() -> Result {
    let root = TempDir::new()?;
    let recipe = RECIPE.replace(
        "[fixtures]",
        "[paths]\ninputs = 'source'\nexpected = 'golden'\n[fixtures]",
    );
    setup(&root, &recipe, "source", "golden")?;
    let suite = Suite::load(root.path().join("tests/cases.toml"))?;
    let mut cx = TestContext::new("/bin/cat", root.path()).case("copy")?;
    assert_eq!(cx.fixtures().read_input("data.bin")?, b"a\0\xff");
    assert_eq!(cx.fixtures().read_expected("copy.out")?, b"a\0\xff");
    let copied = cx.workspace()?.copy_input("data.bin", "copied")?;
    assert_eq!(fs::read(copied)?, b"a\0\xff");
    root.child("tests/golden/copy.out").write_str("old")?;
    let suite = Suite::load(suite.path())?;
    let stage = TempDir::new()?;
    let destination = stage.path().join("capture");
    recording::record(&suite, &destination)?;
    assert_eq!(
        recording::apply(&suite, &destination)?,
        [std::path::PathBuf::from("golden/copy.out")]
    );
    assert_eq!(
        fs::read(root.path().join("tests/golden/copy.out"))?,
        b"a\0\xff"
    );
    Ok(())
}

#[test]
fn invalid_aliases_defaults_and_paths_fail_before_execution() -> Result {
    for recipe in [
        RECIPE.replace("fixture = \"text\"", "fixture = \"absent\""),
        RECIPE.replace("data.bin", "missing.bin"),
        RECIPE.replace("data.bin", "../data.bin"),
        RECIPE.replace("data.bin", "/tmp/data.bin"),
        RECIPE.replace("fixture = \"text\"", "fixture = \"text\", typo = true"),
        RECIPE.replace(
            "[fixtures]",
            "[paths]\ninputs = 'same'\nexpected = 'same'\n[fixtures]",
        ),
        RECIPE.replace("reference = \"cat\"", "reference = \"unknown\""),
        RECIPE.replace("name = \"copy\"", "name = \"missing\""),
        RECIPE.replace(
            "stdout_file = \"copy.out\"",
            "stdout_file = \"../copy.out\"",
        ),
        RECIPE.replace("schema = 1", "schema = 2"),
    ] {
        let root = TempDir::new()?;
        setup(&root, &recipe, "inputs", "expected")?;
        assert!(
            Suite::load(root.path().join("tests/cases.toml")).is_err(),
            "accepted {recipe}"
        );
    }
    Ok(())
}

#[test]
fn manual_origins_and_case_references_override_the_suite_default() -> Result {
    let root = TempDir::new()?;
    let recipe = RECIPE
        .replace(
            "[references.cat]",
            "[references.other]\nprogram = '/bin/cat'\nplatform = 'PLATFORM'\n[references.cat]",
        )
        .replace(
            "name = \"copy\"",
            "name = 'copy'\norigin = { reference = 'other' }",
        )
        .replace(
            "name = \"pipe\"",
            "name = 'pipe'\norigin = { manual = 'Concatenating two identical byte sequences.' }",
        );
    setup(&root, &recipe, "inputs", "expected")?;
    let suite = Suite::load(root.path().join("tests/cases.toml"))?;
    assert_eq!(
        suite.case("copy")?.origin.reference.as_deref(),
        Some("other")
    );
    assert!(suite.case("pipe")?.origin.reference.is_none());
    assert_eq!(suite.case("file")?.origin.reference.as_deref(), Some("cat"));
    Ok(())
}

#[test]
fn reference_only_operands_are_hashed_and_directory_aliases_are_supported() -> Result {
    let root = TempDir::new()?;
    let recipe = RECIPE.replace("text = \"data.bin\"", "text = 'data.bin'\nall = '.'")
        .replace("args = [{ fixture = \"text\" }]", "args = []\ninputs = ['all']\norigin = { args = [{ fixture = 'text' }], reason = 'Read the reference operand explicitly.' }");
    setup(&root, &recipe, "inputs", "expected")?;
    let suite = Suite::load(root.path().join("tests/cases.toml"))?;
    assert_eq!(
        suite.case("copy")?.inputs,
        [
            std::path::PathBuf::from("inputs"),
            std::path::PathBuf::from("inputs/data.bin")
        ]
    );
    let stage = TempDir::new()?;
    let destination = stage.path().join("capture");
    recording::record(&suite, &destination)?;
    root.child("tests/inputs/new.bin")
        .write_str("new dependency")?;
    assert!(recording::apply(&suite, &destination).is_err());
    assert_eq!(
        fs::read(root.path().join("tests/expected/copy.out"))?,
        b"a\0\xff"
    );
    Ok(())
}

#[test]
fn fixture_arrays_preserve_argument_order_repetitions_and_reference_recording() -> Result {
    let root = TempDir::new()?;
    let recipe = r#"schema = 1
binary = "sample"
reference = "cat"
[fixtures]
first = "first file"
second = "second file"
[references.cat]
program = "/bin/cat"
platform = "PLATFORM"
[[cases]]
name = "copy"
args = ["-u", { fixtures = ["second", "first", "second"] }, { fixtures = [] }]
origin = { args = [{ fixtures = [] }, "-u", { fixtures = ["second", "first"] }, { fixture = "second" }], reason = "Verify equivalent grouped and single reference operands." }
expect = { exit = 0 }
"#;
    setup(&root, recipe, "inputs", "expected")?;
    root.child("tests/inputs/first file").write_binary(b"a\0")?;
    root.child("tests/inputs/second file")
        .write_binary(b"\xffb")?;
    root.child("tests/expected/copy.out")
        .write_binary(b"\xffba\0\xffb")?;
    let suite = Suite::load(root.path().join("tests/cases.toml"))?;
    let case = suite.case("copy")?;
    assert_eq!(
        case.args,
        [
            "-u",
            "tests/inputs/second file",
            "tests/inputs/first file",
            "tests/inputs/second file"
        ]
    );
    assert_eq!(case.origin.args.as_ref(), Some(&case.args));
    assert_eq!(case.inputs.len(), 2);
    TestContext::new("/bin/cat", root.path())
        .case("copy")?
        .check()?;
    let stage = TempDir::new()?;
    let destination = stage.path().join("capture");
    recording::record(&suite, &destination)?;
    assert_eq!(
        recording::preview(&suite, &destination)?,
        Vec::<std::path::PathBuf>::new()
    );
    for invalid in [
        "{ fixtures = [\"second\", \"absent\"] }",
        "{ fixture = \"first\", fixtures = [\"second\"] }",
        "{ fixtures = [\"second\"], typo = true }",
    ] {
        root.child("tests/cases.toml").write_str(
            &recipe
                .replace(
                    "{ fixtures = [\"second\", \"first\", \"second\"] }",
                    invalid,
                )
                .replace("PLATFORM", std::env::consts::OS),
        )?;
        assert!(Suite::load(root.path().join("tests/cases.toml")).is_err());
    }
    Ok(())
}
