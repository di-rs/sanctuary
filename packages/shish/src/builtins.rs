//! Sanctuary utilities registered after Brush's defaults, replacing their entries.

use std::collections::HashMap;
use std::process::ExitCode;
use std::sync::atomic::Ordering;

use brush_core::builtins::{
    Builtin, ContentOptions, ContentType, Invocation, ParseArgs, Registration, UsageError,
};
use brush_core::commands::{ProgramEnvironment, compose_launch_request};
use brush_core::extensions::{DefaultShellExtensions, ProcessLauncher as _};
use brush_core::processes::{ProcessGroup, ProcessWaitResult};
use brush_core::{Error, ExecutionContext, ExecutionResult, ShellExtensions};

use crate::commands::COMMANDS;

const PREFIX: &str = "shish-builtin/";

pub fn register(builtins: &mut HashMap<String, Registration<DefaultShellExtensions>>) {
    builtins.insert("true".into(), Registration::of::<Status<true>>());
    builtins.insert("false".into(), Registration::of::<Status<false>>());
    for &(name, _) in COMMANDS {
        builtins.insert(name.into(), Registration::of::<Utility>());
    }
}

pub fn run_utility() -> Option<ExitCode> {
    let argv0 = std::env::args_os().next()?;
    let name = argv0.to_str()?.strip_prefix(PREFIX)?;
    COMMANDS
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(_, run)| run())
}

struct Utility(Vec<String>);

impl ParseArgs for Utility {
    fn content(name: &str, _kind: ContentType, _options: &ContentOptions) -> Result<String, Error> {
        Ok(format!(
            "{name}: Sanctuary builtin. See the {name} command reference.\n"
        ))
    }

    fn parse(invocation: Invocation<'_>) -> Result<Self, UsageError> {
        Ok(Self(
            invocation
                .into_args()
                .into_iter()
                .map(String::from)
                .collect(),
        ))
    }
}

impl<SE: ShellExtensions> Builtin<SE> for Utility {
    type Error = Error;

    async fn execute(self, context: ExecutionContext<'_, SE>) -> Result<ExecutionResult, Error> {
        let program = std::env::current_exe()?;
        let argv0 = format!("{PREFIX}{}", context.command_name);
        let mut request = compose_launch_request(
            &context,
            &program,
            &argv0,
            &self.0,
            ProgramEnvironment::Command,
        );
        // Background jobs don't watch for interrupts, and Ctrl+C must not reach their programs.
        if context.shell.options().enable_job_control
            && crate::interrupt::is_background(context.shell)
        {
            request.process_group = ProcessGroup::New {
                take_foreground: false,
            };
        }
        let mut child = context.shell.process_launcher().spawn(request)?;
        loop {
            if let ProcessWaitResult::Completed(result) = child.wait().await? {
                if child.is_interrupted()
                    && let Some(flag) = context.shell.interrupt_flag()
                {
                    flag.store(true, Ordering::Relaxed);
                }
                return Ok(result);
            }
        }
    }
}

struct Status<const SUCCESS: bool>;

impl<const SUCCESS: bool> Status<SUCCESS> {
    const fn exit_status() -> u8 {
        if SUCCESS {
            sanctuary_true::exit_status()
        } else {
            sanctuary_false::exit_status()
        }
    }
}

impl<const SUCCESS: bool> ParseArgs for Status<SUCCESS> {
    fn content(name: &str, _kind: ContentType, _options: &ContentOptions) -> Result<String, Error> {
        Ok(format!(
            "{name}: Sanctuary builtin; ignore arguments and return {}.\n",
            Self::exit_status()
        ))
    }

    fn parse(_invocation: Invocation<'_>) -> Result<Self, UsageError> {
        Ok(Self)
    }
}

impl<const SUCCESS: bool, SE: ShellExtensions> Builtin<SE> for Status<SUCCESS> {
    type Error = Error;

    fn execute(
        self,
        _context: ExecutionContext<'_, SE>,
    ) -> impl Future<Output = Result<ExecutionResult, Error>> {
        std::future::ready(Ok(
            brush_core::ExecutionExitCode::from(Self::exit_status()).into()
        ))
    }
}
