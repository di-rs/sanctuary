//! Independent reference execution; normal catalog tests never call this module.
use crate::{
    Error, Result,
    catalog::{Case, Reference, Suite},
    context::{PreparedInput, capture, check_bytes, check_status},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    process::{Output, Stdio},
};

/// Identity of the executable actually used for a reference capture.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub program: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argv0: Option<PathBuf>,
    pub sha256: String,
    pub platform: String,
    pub os_release: String,
    pub version: Option<String>,
}

/// A captured independent result and the effective invocation metadata.
pub struct Capture {
    pub identity: Identity,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub output: Output,
}

/// Execute the selected reference with the case's inputs and explicit overrides.
/// # Errors
/// Rejects unavailable/wrong-platform references and unexpected status or stderr.
pub fn run(suite: &Suite, case: &Case) -> Result<Capture> {
    let name = case
        .origin
        .reference
        .as_ref()
        .ok_or_else(|| Error::new(format!("case {:?} has a manual expectation", case.name)))?;
    let reference = suite
        .references
        .get(name)
        .ok_or_else(|| Error::new(format!("unknown reference {name:?}")))?;
    if reference.platform != std::env::consts::OS {
        return Err(Error::new(format!(
            "reference {name:?} requires {}, this host is {}; no fallback is used",
            reference.platform,
            std::env::consts::OS
        )));
    }
    let program = reference.program.canonicalize().map_err(|error| {
        Error::caused_by(
            format!(
                "reference {name:?} is unavailable at {}",
                reference.program.display()
            ),
            error,
        )
    })?;
    let workspace_build = suite.package_dir().ancestors().any(|directory| {
        directory.join("Cargo.toml").is_file()
            && directory
                .join("target")
                .canonicalize()
                .is_ok_and(|target| program.starts_with(target))
    });
    let custom_build = std::env::var_os("CARGO_TARGET_DIR")
        .and_then(|path| fs::canonicalize(path).ok())
        .is_some_and(|target| program.starts_with(target));
    if workspace_build || custom_build {
        return Err(Error::new(
            "reference program is inside the Cargo build directory",
        ));
    }
    let identity = identity(&reference.program, &reference.version_args)?;
    let (args, env) = invocation(suite, case, reference);
    let mut command = reference_command(&reference.program, suite.package_dir());
    let directory = suite.case_directory(case)?;
    if let Some(directory) = &directory {
        command.current_dir(directory.path());
    }
    command.args(args).envs(&env);
    let output = PreparedInput::load(suite, case.stdin.as_ref())?.capture(command)?;
    check_status(
        &case.name,
        &output,
        case.origin.exit.unwrap_or(case.expect.exit),
    )?;
    let (_, stderr) = case.expect.bytes(suite)?;
    let stderr = case
        .origin
        .stderr
        .as_ref()
        .map_or(stderr, |text| text.as_bytes().to_vec());
    check_bytes(&case.name, "reference stderr", &output.stderr, &stderr)?;
    Ok(Capture {
        identity,
        args: args.to_vec(),
        env,
        output,
    })
}

pub(crate) fn invocation<'a>(
    suite: &Suite,
    case: &'a Case,
    reference: &Reference,
) -> (&'a [String], BTreeMap<String, String>) {
    let args = case.origin.args.as_deref().unwrap_or(&case.args);
    let mut env = crate::default_environment();
    env.extend(suite.env.clone());
    env.extend(case.env.clone());
    env.extend(reference.env.clone());
    env.extend(case.origin.env.clone());
    (args, env)
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut hex = String::new();
    for byte in Sha256::digest(bytes) {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Compare an automatic case with its independent reference and committed contract.
/// # Errors
/// Reports invalid ownership, candidate/reference failures, or differing output.
pub fn compare(suite: &Suite, case: &Case, candidate: &std::path::Path) -> Result {
    if case.execution == crate::catalog::Execution::Rust {
        return Err(Error::new(format!(
            "case {:?} requires native Rust tests",
            case.name
        )));
    }
    if let Some(name) = &case.origin.reference {
        let reference = suite
            .references
            .get(name)
            .ok_or_else(|| Error::new("unknown reference"))?;
        if hash(&fs::read(candidate)?) == hash(&fs::read(&reference.program)?) {
            return Err(Error::new(
                "candidate and reference must be independent executables",
            ));
        }
    }
    let test = crate::TestContext::new(candidate, suite.package_dir());
    let mut context = crate::Context::prepare(test, suite, case)?;
    context.check()?;
    if case.origin.reference.is_some() {
        let captured = run(suite, case)?;
        let mut expected = captured.output.stdout;
        if let Some(adapt) = &case.adapt {
            expected = adapt.expected_stdout.apply(&expected);
        }
        check_bytes(
            &case.name,
            "reference vs candidate stdout",
            &context.run()?.stdout,
            &expected,
        )?;
    }
    Ok(())
}

fn reference_command(
    program: &std::path::Path,
    directory: &std::path::Path,
) -> std::process::Command {
    let mut command = crate::std_command(program, directory);
    #[cfg(unix)]
    if let Some(name) = program.file_name() {
        std::os::unix::process::CommandExt::arg0(&mut command, name);
    }
    command
}

pub(crate) fn identity(program: &std::path::Path, version_args: &[String]) -> Result<Identity> {
    let (release_tool, release_args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("/usr/bin/sw_vers", &[])
    } else {
        ("/usr/bin/uname", &["-sr"])
    };
    let mut command = crate::std_command(release_tool, ".");
    command.args(release_args).stdin(Stdio::null());
    let release = capture(command, None)?;
    check_status("reference identity", &release, 0)?;
    let version = if version_args.is_empty() {
        None
    } else {
        let mut command = reference_command(program, std::path::Path::new("."));
        command.args(version_args).stdin(Stdio::null());
        let output = capture(command, None)?;
        check_status("reference version", &output, 0)?;
        Some(
            String::from_utf8(output.stdout)
                .map_err(|error| Error::caused_by("reference version is not UTF-8", error))?,
        )
    };
    Ok(Identity {
        program: program.canonicalize()?,
        argv0: if cfg!(unix) {
            program.file_name().map(PathBuf::from)
        } else {
            Some(program.to_owned())
        },
        sha256: hash(&fs::read(program)?),
        platform: std::env::consts::OS.to_owned(),
        os_release: String::from_utf8(release.stdout)
            .map_err(|error| Error::caused_by("OS release is not UTF-8", error))?,
        version,
    })
}
