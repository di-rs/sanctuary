#![doc = include_str!("../README.md")]

use std::{collections::BTreeMap, io::Write, process::ExitCode};

use clap::{Arg, ArgAction, Command, CommandFactory};
use serde_json::{Value, json};

/// Opt a parser into schema-aware startup.
pub use cli_schema_macros::Schema;

/// Metadata support declared on the CLI type and consumed by the shared runner.
pub trait Schema: Sized {
    /// Emit the metadata request, or let normal startup continue.
    fn export_schema() -> Option<ExitCode>;

    /// Run custom startup only when metadata was not requested.
    fn run<R: SchemaExit>(operation: impl FnOnce() -> R) -> R {
        Self::export_schema().map_or_else(operation, R::from_schema_exit)
    }
}

/// Entry-point return types supported by [`Schema::run`].
pub trait SchemaExit {
    fn from_schema_exit(status: ExitCode) -> Self;
}

impl SchemaExit for ExitCode {
    fn from_schema_exit(status: ExitCode) -> Self {
        status
    }
}

impl<E> SchemaExit for Result<ExitCode, E> {
    fn from_schema_exit(status: ExitCode) -> Self {
        Ok(status)
    }
}

fn requested() -> bool {
    std::env::var_os("SANCTUARY_CLI_SCHEMA").is_some_and(|value| value == "1")
        && std::env::args_os().skip(1).eq(["--help"])
}

/// Export the parser's public interface when the metadata invocation is requested.
/// Call before initializing logging or performing application work.
#[must_use]
pub fn emit<C: CommandFactory>() -> Option<ExitCode> {
    requested().then(|| print(&schema(C::command())))
}

/// Export an argument-insensitive utility, without adding help or version flags.
#[must_use]
pub fn emit_empty(name: &'static str, about: &'static str) -> Option<ExitCode> {
    requested().then(|| print(&empty_schema(name, about)))
}

fn empty_schema(name: &str, about: &str) -> Value {
    json!({"schema_version": 1, "command": {
        "name": name, "about": about, "long_about": null,
        "usage": format!("Usage: {name}"), "usage_override": null,
        "args": [], "aliases": [], "subcommands": [],
    }})
}

fn print(value: &Value) -> ExitCode {
    let mut stdout = std::io::stdout().lock();
    let result = serde_json::to_writer(&mut stdout, value)
        .map_err(std::io::Error::other)
        .and_then(|()| stdout.write_all(b"\n"))
        .and_then(|()| stdout.flush());
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("could not export CLI schema: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Describe visible commands and arguments. Environment values are never exported.
#[must_use]
pub fn schema(mut command: Command) -> Value {
    command.build();
    json!({"schema_version": 1, "command": describe(&mut command, &[], &BTreeMap::new())})
}

fn describe(
    command: &mut Command,
    path: &[String],
    inherited: &BTreeMap<String, Vec<String>>,
) -> Value {
    let mut owners = inherited.clone();
    for arg in command.get_arguments().filter(|arg| arg.is_global_set()) {
        owners
            .entry(arg.get_id().to_string())
            .or_insert_with(|| path.to_vec());
    }
    let args: Vec<_> = command
        .get_arguments()
        .filter(|arg| {
            !(arg.is_hide_set() || arg.is_hide_short_help_set() && arg.is_hide_long_help_set())
        })
        .map(|arg| {
            argument(
                arg,
                if arg.is_global_set() {
                    owners
                        .get(arg.get_id().as_str())
                        .map_or(path, Vec::as_slice)
                } else {
                    path
                },
            )
        })
        .collect();
    let subcommands: Vec<_> = command
        .get_subcommands_mut()
        .filter(|child| !child.is_hide_set())
        .map(|child| {
            let mut child_path = path.to_vec();
            child_path.push(child.get_name().to_owned());
            describe(child, &child_path, &owners)
        })
        .collect();
    json!({
        "name": command.get_name(),
        "aliases": command.get_visible_aliases().collect::<Vec<_>>(),
        "about": command.get_about().map_or_default(ToString::to_string),
        "long_about": command.get_long_about().map(ToString::to_string),
        "usage": command.render_usage().to_string(),
        "usage_override": command.get_overridden_usage().map(ToString::to_string),
        "args": args,
        "subcommands": subcommands,
    })
}

fn argument(arg: &Arg, owner: &[String]) -> Value {
    let action = match arg.get_action() {
        ArgAction::Set => "set",
        ArgAction::Append => "append",
        ArgAction::SetTrue => "set_true",
        ArgAction::SetFalse => "set_false",
        ArgAction::Count => "count",
        ArgAction::Help | ArgAction::HelpShort | ArgAction::HelpLong => "help",
        ArgAction::Version => "version",
        _ => "unknown",
    };
    let range = arg.get_num_args().unwrap_or_default();
    let mut aliases = Vec::new();
    aliases.extend(
        arg.get_visible_aliases()
            .unwrap_or_default()
            .into_iter()
            .map(|alias| format!("--{alias}")),
    );
    aliases.extend(
        arg.get_visible_short_aliases()
            .unwrap_or_default()
            .into_iter()
            .map(|alias| format!("-{alias}")),
    );
    let defaults: Vec<_> = if arg.is_hide_default_value_set() {
        Vec::new()
    } else {
        arg.get_default_values()
            .iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect()
    };
    let values: Vec<_> = if arg.is_hide_possible_values_set() {
        Vec::new()
    } else {
        arg.get_possible_values()
            .into_iter()
            .filter(|value| !value.is_hide_set())
            .map(|value| value.get_name().to_owned())
            .collect()
    };
    json!({
        "id": arg.get_id().as_str(), "short": arg.get_short().map(|value| value.to_string()), "long": arg.get_long(),
        "aliases": aliases,
        "help": arg.get_help().map_or_default(ToString::to_string),
        "long_help": arg.get_long_help().map(ToString::to_string),
        "value_names": arg.get_value_names().map_or_default(|values| values.iter().map(ToString::to_string).collect::<Vec<_>>()),
        "default_values": defaults, "possible_values": values,
        "required": arg.is_required_set(), "index": arg.get_index(),
        "num_args": {"min": range.min_values(), "max": (range.max_values() != usize::MAX).then_some(range.max_values())},
        "action": action, "global": arg.is_global_set(), "owner": owner,
    })
}

/// Expose a standalone CLI entry point to a multicall executable.
///
/// Call the resulting function only at process startup. It uses the process
/// arguments, descriptors, environment and exit behavior of the original CLI.
#[macro_export]
macro_rules! export_cli {
    () => {
        include!("main.rs");

        #[must_use]
        pub fn run_cli() -> ::std::process::ExitCode {
            ::std::process::Termination::report(main())
        }
    };
    ($library:ident) => {
        #[cfg(not(doctest))]
        extern crate self as $library;

        mod entrypoint {
            $crate::export_cli!();
        }

        pub use entrypoint::run_cli;
    };
}

#[cfg(test)]
mod empty_tests {
    use super::{Command, empty_schema, schema};

    #[test]
    fn argument_insensitive_schemas_match_the_general_exporter() {
        for (name, about) in [
            ("true", "Return success"),
            ("two words", "A quote \" and a newline\n"),
        ] {
            let ordinary = Command::new(name)
                .about(about)
                .disable_help_flag(true)
                .disable_version_flag(true)
                .disable_help_subcommand(true);
            assert_eq!(empty_schema(name, about), schema(ordinary));
        }
    }
}
