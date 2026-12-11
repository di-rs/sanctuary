//! Narrow adapters around published Brush history APIs.

use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;

use brush_core::builtins::{
    Builtin, ContentOptions, ContentType, Invocation, ParseArgs, Registration, UsageError,
};
use brush_core::extensions::DefaultShellExtensions;
use brush_core::{CommandArg, Error, ExecutionContext, ExecutionResult, ShellExtensions};

pub fn builtins<SE: ShellExtensions>(
    set: brush_builtins::BuiltinSet,
) -> HashMap<String, Registration<SE>> {
    let mut registrations = brush_builtins::default_builtins(set);
    if let Some(history) = registrations.get_mut("history") {
        *history = Registration::of::<HistoryCommand>();
    }
    registrations
}

struct HistoryCommand(Vec<CommandArg>);

fn original<SE: ShellExtensions>() -> Result<Registration<SE>, Error> {
    brush_builtins::default_builtins(brush_builtins::BuiltinSet::BashMode)
        .remove("history")
        .ok_or_else(|| brush_core::ErrorKind::HistoryNotEnabled.into())
}

impl ParseArgs for HistoryCommand {
    fn content(name: &str, kind: ContentType, options: &ContentOptions) -> Result<String, Error> {
        original::<DefaultShellExtensions>()?.content(name, kind, options)
    }

    fn parse(invocation: Invocation<'_>) -> Result<Self, UsageError> {
        if let Some(option) = invalid_option(invocation.args()) {
            return Err(UsageError::new(format!(
                "history: invalid option: {option}"
            )));
        }
        let name = invocation.name().to_owned();
        Ok(Self(
            std::iter::once(CommandArg::String(name))
                .chain(invocation.into_args())
                .collect(),
        ))
    }
}

impl<SE: ShellExtensions> Builtin<SE> for HistoryCommand {
    type Error = Error;

    async fn execute(
        self,
        mut context: ExecutionContext<'_, SE>,
    ) -> Result<ExecutionResult, Error> {
        let args = self.0;
        if let [_, CommandArg::String(option), operands @ ..] = args.as_slice()
            && matches!(option.as_str(), "-r" | "-w" | "-a")
            && operands.len() <= 1
            && let filename = operands.first().map(ToString::to_string)
            && filename
                .as_deref()
                .is_none_or(|path| !path.starts_with('-'))
        {
            return if option == "-r" {
                read_history(&mut context, filename)
            } else {
                write_history(&mut context, filename, option == "-a")
            };
        }
        original::<SE>()?.execute(context, args).await
    }
}

fn history_path<SE: ShellExtensions>(
    context: &ExecutionContext<'_, SE>,
    filename: Option<String>,
) -> Option<PathBuf> {
    filename
        .map(PathBuf::from)
        .or_else(|| context.shell.history_file_path())
        .map(|path| context.shell.working_dir().join(path))
}

fn read_history<SE: ShellExtensions>(
    context: &mut ExecutionContext<'_, SE>,
    filename: Option<String>,
) -> Result<ExecutionResult, Error> {
    if context.shell.history().is_none() {
        return Err(brush_core::ErrorKind::HistoryNotEnabled.into());
    }
    let Some(path) = history_path(context, filename) else {
        return Ok(ExecutionResult::success());
    };
    let file = File::open(path)?;
    // Match Brush's startup import size policy. Parse before changing the
    // current history so an I/O failure cannot partially append entries.
    if file.metadata()?.len() > 1024 * 1024 * 1024 {
        return Err(brush_core::ErrorKind::HistoryFileTooLargeToImport.into());
    }
    let imported = brush_core::history::History::import(file)?;
    let history = context
        .shell
        .history_mut()
        .ok_or(brush_core::ErrorKind::HistoryNotEnabled)?;
    for item in imported.iter() {
        history.add(item.clone())?;
    }
    Ok(ExecutionResult::success())
}

fn write_history<SE: ShellExtensions>(
    context: &mut ExecutionContext<'_, SE>,
    filename: Option<String>,
    append: bool,
) -> Result<ExecutionResult, Error> {
    let path = history_path(context, filename);
    let timestamps = context.shell.history_time_format().is_some();
    let history = context
        .shell
        .history_mut()
        .ok_or(brush_core::ErrorKind::HistoryNotEnabled)?;
    if let Some(path) = path {
        history.flush(path, append, append, timestamps)?;
    }
    Ok(ExecutionResult::success())
}

// Brush treats unknown flags as positional arguments and may ignore them when
// a file operation is present. Validate option spelling without interpreting
// counts, file paths, offsets, or the literal arguments to -p/-s.
fn invalid_option(args: &[CommandArg]) -> Option<&str> {
    let mut args = args.iter();
    while let Some(CommandArg::String(arg)) = args.next() {
        if !arg.starts_with('-') || matches!(arg.as_str(), "-" | "--") {
            break;
        }
        if arg == "--help" {
            continue;
        }
        let mut flags = arg.chars();
        flags.next();
        while let Some(flag) = flags.next() {
            match flag {
                'a' | 'n' | 'r' | 'w' | 'c' | 'h' => {}
                'd' => {
                    if flags.as_str().is_empty() {
                        args.next();
                    }
                    break;
                }
                'p' | 's' => return None,
                _ => return Some(arg),
            }
        }
    }
    None
}
