//! Narrow adapters around published Brush history APIs.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;
use std::sync::OnceLock;

use brush_core::builtins::{
    Builtin, ContentOptions, ContentType, Invocation, ParseArgs, Registration, UsageError,
};
use brush_core::extensions::DefaultShellExtensions;
use brush_core::{CommandArg, Error, ExecutionContext, ExecutionResult, ShellExtensions};

static BRUSH_HISTORY: OnceLock<Registration<DefaultShellExtensions>> = OnceLock::new();

pub fn builtins(
    set: brush_builtins::BuiltinSet,
) -> HashMap<String, Registration<DefaultShellExtensions>> {
    let mut registrations = brush_builtins::default_builtins(set);
    if let Some(history) = registrations.get_mut("history") {
        let original = std::mem::replace(history, Registration::of::<HistoryCommand>());
        BRUSH_HISTORY.get_or_init(|| original);
    }
    registrations
}

struct HistoryCommand(Vec<CommandArg>);

fn original() -> Result<&'static Registration<DefaultShellExtensions>, Error> {
    BRUSH_HISTORY
        .get()
        .ok_or_else(|| brush_core::ErrorKind::HistoryNotEnabled.into())
}

impl ParseArgs for HistoryCommand {
    fn content(name: &str, kind: ContentType, options: &ContentOptions) -> Result<String, Error> {
        original()?.content(name, kind, options)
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

impl Builtin<DefaultShellExtensions> for HistoryCommand {
    type Error = Error;

    async fn execute(
        self,
        mut context: ExecutionContext<'_, DefaultShellExtensions>,
    ) -> Result<ExecutionResult, Error> {
        let args = self.0;
        let Some(operation) = file_operation(&args) else {
            return original()?.execute(context, args).await;
        };
        if operation.clear {
            context
                .shell
                .history_mut()
                .ok_or(brush_core::ErrorKind::HistoryNotEnabled)?
                .clear()?;
        }
        match operation.action {
            FileAction::Read => read_history(&mut context, operation.filename),
            FileAction::Write | FileAction::Append => {
                save(
                    context.shell,
                    operation.filename,
                    operation.action == FileAction::Append,
                )?;
                Ok(ExecutionResult::success())
            }
        }
    }
}

#[derive(PartialEq)]
enum FileAction {
    Read,
    Write,
    Append,
}

struct FileOperation<'a> {
    action: FileAction,
    clear: bool,
    filename: Option<&'a str>,
}

fn file_operation(args: &[CommandArg]) -> Option<FileOperation<'_>> {
    let (_, mut operands) = args.split_first()?;
    let mut action = None;
    let mut clear = false;
    while let [CommandArg::String(word), rest @ ..] = operands {
        if word == "--" {
            operands = rest;
            break;
        }
        let Some(flags) = word.strip_prefix('-').filter(|flags| !flags.is_empty()) else {
            break;
        };
        for flag in flags.chars() {
            let next = match flag {
                'c' => {
                    clear = true;
                    continue;
                }
                'p' | 's' => continue,
                'r' => FileAction::Read,
                'w' => FileAction::Write,
                'a' => FileAction::Append,
                _ => return None,
            };
            if action.as_ref().is_some_and(|old| *old != next) {
                return None;
            }
            action = Some(next);
        }
        operands = rest;
    }
    // Bash and Brush use only the first operand as the history filename.
    let filename = match operands {
        [] => None,
        [CommandArg::String(path), ..] => Some(path.as_str()),
        _ => return None,
    };
    Some(FileOperation {
        action: action?,
        clear,
        filename,
    })
}

fn history_path<SE: ShellExtensions>(
    shell: &brush_core::Shell<SE>,
    filename: Option<&str>,
) -> Option<PathBuf> {
    filename
        .map(PathBuf::from)
        .or_else(|| shell.history_file_path())
        .map(|path| shell.working_dir().join(path))
}

fn read_history<SE: ShellExtensions>(
    context: &mut ExecutionContext<'_, SE>,
    filename: Option<&str>,
) -> Result<ExecutionResult, Error> {
    if context.shell.history().is_none() {
        return Err(brush_core::ErrorKind::HistoryNotEnabled.into());
    }
    let Some(path) = history_path(context.shell, filename) else {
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

pub fn save<SE: ShellExtensions>(
    shell: &mut brush_core::Shell<SE>,
    filename: Option<&str>,
    append: bool,
) -> Result<(), Error> {
    let Some(path) = history_path(shell, filename) else {
        return Ok(());
    };
    let timestamps = shell.history_time_format().is_some();
    let history = shell
        .history_mut()
        .ok_or(brush_core::ErrorKind::HistoryNotEnabled)?;
    let file = File::options()
        .write(true)
        .create(true)
        .append(append)
        .truncate(!append)
        .mode(0o600)
        .open(path)?;
    let mut writer = BufWriter::new(file);
    for item in history.iter().filter(|item| !append || item.dirty) {
        if timestamps && let Some(timestamp) = item.timestamp {
            writeln!(writer, "#{}", timestamp.format_local("%s"))?;
        }
        writeln!(writer, "{}", item.command_line)?;
    }
    writer.flush()?;
    if append {
        for item in history.clone().iter().filter(|item| item.dirty) {
            let mut saved = item.clone();
            saved.dirty = false;
            history.update_by_id(item.id, saved)?;
        }
    }
    Ok(())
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
