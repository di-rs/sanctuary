use cli_testing::{TestContext, cli_test};
use predicates::prelude::*;

const FILE1: &str = "tests/inputs/file1.txt";
const BLANK: &str = "tests/inputs/blank.txt";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn gen_bad_file() -> String {
    "tests/file/doesnt/exist".to_owned()
}

#[cli_test]
fn dies_bad_file1(cx: &TestContext) -> Result<()> {
    let bad = gen_bad_file();
    let expected = format!("{bad}: .* [(]os error 2[)]");
    cx.cmd()
        .args([&bad, FILE1])
        .assert()
        .failure()
        .stderr(predicate::str::is_match(expected)?);
    Ok(())
}

#[cli_test]
fn dies_bad_file2(cx: &TestContext) -> Result<()> {
    let bad = gen_bad_file();
    let expected = format!("{bad}: .* [(]os error 2[)]");
    cx.cmd()
        .args([FILE1, &bad])
        .assert()
        .failure()
        .stderr(predicate::str::is_match(expected)?);
    Ok(())
}

#[cli_test]
fn stdin_on_either_side_emits_visible_columns(cx: &TestContext) {
    for (args, expected) in [
        (["-", FILE1], "\t\ta\n\tb\nbb\n\tc\n\td\nz\n"),
        ([FILE1, "-"], "\t\ta\nb\n\tbb\nc\nd\n\tz\n"),
    ] {
        cx.cmd()
            .args(args)
            .write_stdin("a\nbb\nz")
            .assert()
            .success()
            .stdout(expected)
            .stderr("");
    }
}

#[cli_test]
fn custom_delimiter_handles_blank_common_line(cx: &TestContext) {
    for (delimiter, expected) in [("::", "::::\nα\n"), ("", "\nα\n")] {
        cx.cmd()
            .args(["-d", delimiter, "-", BLANK])
            .write_stdin("\nα")
            .assert()
            .success()
            .stdout(expected)
            .stderr("");
    }
}

#[cli_test]
fn insensitive_stdin_matches_common_column(cx: &TestContext) {
    cx.cmd()
        .args(["-i", "-12", "-", FILE1])
        .write_stdin("A\nC")
        .assert()
        .success()
        .stdout("a\nc\n")
        .stderr("");
}

#[cfg(unix)]
#[cli_test]
fn terminal_receives_a_common_line_before_stdin_closes(cx: &TestContext) -> Result<()> {
    let candidate = cx.std_command();
    let status = std::process::Command::new("python3")
        .args(["-c", r"
import os, pty, select, subprocess, sys, time
master, slave = pty.openpty()
try:
    with subprocess.Popen([sys.argv[1], '-', sys.argv[2]], stdin=subprocess.PIPE, stdout=slave) as child:
        try:
            child.stdin.write(b'a\n')
            child.stdin.flush()
            deadline = time.monotonic() + 5
            line = bytearray()
            while b'\n' not in line:
                remaining = deadline - time.monotonic()
                if remaining <= 0 or not select.select([master], [], [], remaining)[0]:
                    raise RuntimeError(f'timed out waiting for a terminal line: {line!r}')
                chunk = os.read(master, 64)
                if not chunk:
                    raise RuntimeError(f'terminal closed before the first line: {line!r}')
                line.extend(chunk)
            if line.replace(b'\r\n', b'\n') != b'\t\ta\n':
                raise RuntimeError(f'unexpected terminal output: {line!r}')
        finally:
            child.stdin.close()
            child.wait(timeout=5)
finally:
    os.close(master)
    os.close(slave)
"])
        .arg(candidate.get_program())
        .arg(FILE1)
        .status()?;
    if !status.success() {
        return Err("terminal comparison failed".into());
    }
    Ok(())
}

// insensitive

#[cli_test]
fn malformed_input_is_not_eof(cx: &TestContext) -> Result<()> {
    let dir = assert_fs::TempDir::new()?;
    let empty = dir.path().join("empty");
    std::fs::write(&empty, b"")?;
    cx.cmd()
        .arg("-")
        .arg(empty)
        .write_stdin(b"a\n\xff\nz\n")
        .assert()
        .code(65)
        .stdout("a\n")
        .stderr(predicates::str::contains("Error:"));
    Ok(())
}

#[cli_test]
fn reports_common_line_before_later_decode_error(cx: &TestContext) -> Result<()> {
    let dir = assert_fs::TempDir::new()?;
    let input = dir.path().join("input");
    std::fs::write(&input, b"a\nz\n")?;
    let stdin = std::path::Path::new("-");
    for args in [[stdin, &input], [&input, stdin]] {
        cx.cmd()
            .args(args)
            .write_stdin(b"a\n\xff\n")
            .assert()
            .code(65)
            .stdout("\t\ta\n")
            .stderr("Error: stream did not contain valid UTF-8\n");
    }
    Ok(())
}

#[test]
fn exports_public_cli_schema_without_application_side_effects()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let value =
        cli_testing::assert_cli_schema(cli_testing::cargo_bin_cmd!(), env!("CARGO_PKG_NAME"))?;
    let args = value["command"]["args"]
        .as_array()
        .ok_or("missing arguments")?;
    if args
        .iter()
        .filter(|arg| arg["required"] == true && arg["index"].is_number())
        .count()
        != 2
    {
        return Err("required file operands were lost".into());
    }
    Ok(())
}

cli_testing::readme_example!(0, "red\n");
