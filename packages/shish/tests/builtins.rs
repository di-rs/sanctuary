use assert_fs::prelude::*;
use cli_testing::cargo_bin_cmd;

#[test]
fn status_builtins_ignore_arguments_without_external_programs() {
    for (name, status) in [("true", 0), ("false", 1)] {
        cargo_bin_cmd!()
            .env("PATH", "")
            .args(["-c", &format!("{name} --help --version ignored")])
            .assert()
            .code(status)
            .stdout("")
            .stderr("");
    }
}

#[test]
fn false_controls_conditions_and_pipeline_status() {
    cargo_bin_cmd!()
        .env("PATH", "")
        .args(["-c", "if false; then exit 42; fi; true | false"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
}

#[test]
fn in_process_utilities_do_not_initialize_standalone_logging() {
    let directory = assert_fs::TempDir::new().unwrap();
    let logs = directory.child("logs");
    cargo_bin_cmd!()
        .env("PATH", "")
        .env("SANCTUARY_LOG_LEVEL", "info")
        .env("SANCTUARY_LOG_DIR", logs.path())
        .args(["-c", "false; true"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    logs.assert(predicates::path::missing());
}

fn utility_names() -> anyhow::Result<Vec<String>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../buildins");
    let mut names = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        if entry.path().join("Cargo.toml").is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    anyhow::ensure!(!names.is_empty());
    Ok(names)
}

#[test]
fn every_sanctuary_command_is_a_builtin() -> anyhow::Result<()> {
    let names = utility_names()?;
    for mode in ["--posix", "--bash"] {
        let script = names
            .iter()
            .map(|name| format!("type -at {name}"))
            .collect::<Vec<_>>()
            .join("; ");
        let expected = names
            .iter()
            .map(|name| {
                if mode == "--bash" && name == "time" {
                    "keyword\nbuiltin\n"
                } else {
                    "builtin\n"
                }
            })
            .collect::<String>();
        cargo_bin_cmd!()
            .env("PATH", "/missing")
            .args([mode, "-c", &script])
            .assert()
            .code(0)
            .stdout(expected)
            .stderr("");
    }
    Ok(())
}

#[test]
fn system_utilities_come_from_path() -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let home = assert_fs::TempDir::new()?;
    let external = home.child("sort");
    external.write_str("#!/bin/sh\necho external\n")?;
    std::fs::set_permissions(external.path(), std::fs::Permissions::from_mode(0o755))?;
    for mode in ["--posix", "--bash"] {
        cargo_bin_cmd!()
            .env("PATH", home.path())
            .args([mode, "--system-utilities", "-c", "sort; uniq"])
            .assert()
            .code(127)
            .stdout("external\n")
            .stderr(predicates::str::contains("uniq"));
    }
    Ok(())
}

#[test]
fn pipeline_uses_sanctuary_commands_with_no_path() {
    for mode in ["--posix", "--bash"] {
        cargo_bin_cmd!()
            .env("PATH", "/missing")
            .env("SANCTUARY_LOG_LEVEL", "off")
            .args([
                mode,
                "-c",
                "printf 'beta\\nalpha\\nalpha\\n' | sort | uniq | head -n 1 | tr a-z A-Z",
            ])
            .timeout(std::time::Duration::from_secs(8))
            .assert()
            .code(0)
            .stdout("ALPHA\n")
            .stderr("");
    }
}

#[test]
fn each_utility_dispatches_to_its_own_parser() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut names = utility_names()?;
    names.retain(|name| !matches!(name.as_str(), "true" | "false"));
    let script = names
        .iter()
        .map(|name| format!("command {name} --help"))
        .collect::<Vec<_>>()
        .join(" && ");
    let result = cargo_bin_cmd!()
        .env_clear()
        .env("HOME", home.path())
        .env("PATH", "/missing")
        .env("SANCTUARY_CLI_SCHEMA", "1")
        .current_dir(home.path())
        .args(["--bash", "-c", &script])
        .assert()
        .code(0)
        .stderr("");
    let mut lines = std::str::from_utf8(&result.get_output().stdout)?.lines();
    for name in names {
        let line = lines
            .next()
            .ok_or_else(|| anyhow::anyhow!("no schema for {name}"))?;
        let schema: serde_json::Value = serde_json::from_str(line)?;
        anyhow::ensure!(
            schema
                .pointer("/command/name")
                .and_then(serde_json::Value::as_str)
                == Some(&name),
            "wrong schema for {name}"
        );
    }
    anyhow::ensure!(lines.next().is_none());
    Ok(())
}

#[test]
fn command_bypasses_a_function_and_explicit_paths_bypass_builtins() -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let home = assert_fs::TempDir::new()?;
    let external = home.child("cat");
    external.write_str("#!/bin/sh\necho external\n")?;
    std::fs::set_permissions(external.path(), std::fs::Permissions::from_mode(0o755))?;
    cargo_bin_cmd!()
        .env("PATH", home.path())
        .current_dir(home.path())
        .args([
            "--bash",
            "-c",
            "cat() { echo function; }; cat; printf 'builtin\\n' | command cat; ./cat",
        ])
        .assert()
        .code(0)
        .stdout("function\nbuiltin\nexternal\n")
        .stderr("");
    Ok(())
}

#[test]
fn utility_uses_shell_directory_redirection_and_temporary_environment() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("sub").create_dir_all()?;
    cargo_bin_cmd!()
        .env("PATH", "/missing")
        .env_remove("SHISH_MARK")
        .current_dir(home.path())
        .args(["-c", "cd sub && SHISH_MARK='one $two' printenv SHISH_MARK > marker && cat < marker && printenv SHISH_MARK"])
        .assert()
        .code(1)
        .stdout("one $two\n")
        .stderr("");
    home.child("sub/marker").assert("one $two\n");
    home.child("marker").assert(predicates::path::missing());
    Ok(())
}

#[test]
fn utility_pipeline_preserves_binary_data_and_handles_closed_readers() {
    let input = [0, 0xff, b'\n', b'$'].repeat(65_536);
    cargo_bin_cmd!()
        .env("PATH", "/missing")
        .args(["-c", "base64 | cat | base64 -d; yes done | head -n 1"])
        .write_stdin(input.clone())
        .timeout(std::time::Duration::from_secs(8))
        .assert()
        .code(0)
        .stdout([input, b"done\n".to_vec()].concat())
        .stderr("");
}

#[test]
fn forked_setsid_executes_the_program_and_returns_its_status() {
    for mode in ["--posix", "--bash"] {
        cargo_bin_cmd!()
            .env("PATH", "/missing")
            .args([
                mode,
                "-c",
                "setsid -f -w /bin/sh -c 'printf ready; exit 23'",
            ])
            .timeout(std::time::Duration::from_secs(8))
            .assert()
            .code(23)
            .stdout("ready")
            .stderr("");
    }
}

#[test]
fn a_utility_error_does_not_exit_the_shell() {
    cargo_bin_cmd!()
        .env("PATH", "/missing")
        .args(["-c", "cat absent; echo status=$?"])
        .assert()
        .code(0)
        .stdout("status=1\n")
        .stderr(predicates::str::starts_with("Failed to open absent: "));
}
