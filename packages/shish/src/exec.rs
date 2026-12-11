// Argument syntax adapted from brush-builtins 0.3.0, copyright (c) 2024
// reuben olinsky, under the MIT license in ../vendor/brush-core/LICENSE.

use brush_core::extensions::ProcessLauncher as _;
use brush_core::processes::ProcessWaitResult;
use brush_core::{
    Error, ErrorKind, ExecutionContext, ExecutionControlFlow, ExecutionResult, ShellExtensions,
    builtins, commands,
};

/// Exec the provided command.
#[derive(winnow_args::Args)]
#[arg(disable_help_short, disable_version_flag, disable_help_subcommand)]
pub struct ExecCommand {
    /// Exec command with an empty environment.
    #[arg(short = 'c')]
    empty_environment: bool,
    /// Exec command as a login shell.
    #[arg(short = 'l')]
    exec_as_login: bool,
    /// Pass given name as zeroth argument to command.
    #[arg(short = 'a', value_name = "NAME", allow_hyphen_values)]
    name_for_argv0: Option<String>,
    /// Command and args.
    #[arg(positional, double_dash = "automatic")]
    args: Vec<String>,
}

brush_winnow_args_adapter::impl_parse_args!(ExecCommand);

impl<SE: ShellExtensions> builtins::Builtin<SE> for ExecCommand {
    type Error = Error;

    async fn execute(self, context: ExecutionContext<'_, SE>) -> Result<ExecutionResult, Error> {
        let Some((name, args)) = self.args.split_first() else {
            let fds = context.iter_fds().into();
            *context.shell.open_files_mut() = fds;
            return Ok(ExecutionResult::success());
        };
        let Some(program) = context.shell.resolve_external_command(name) else {
            return Ok(launch_failure(
                &context,
                ErrorKind::CommandNotFound(name.clone()),
            ));
        };
        let mut argv0 = self.name_for_argv0.unwrap_or_else(|| name.clone());
        if self.exec_as_login {
            argv0.insert(0, '-');
        }
        let env = if self.empty_environment {
            commands::ProgramEnvironment::Empty
        } else {
            commands::ProgramEnvironment::Exported
        };
        let request = commands::compose_launch_request(&context, &program, &argv0, args, env);
        let launcher = context.shell.process_launcher();
        // Brush subshells share the host process. Wait for the replacement
        // program and end just this shell when its process completes.
        let error = if context.shell.is_subshell() {
            match launcher.spawn(request) {
                Ok(mut child) => loop {
                    if let ProcessWaitResult::Completed(mut result) = child.wait().await? {
                        result.next_control_flow = ExecutionControlFlow::ExitShell;
                        return Ok(result);
                    }
                },
                Err(error) => error,
            }
        } else {
            launcher.exec(request)
        };
        let kind = if error.kind() == std::io::ErrorKind::NotFound {
            ErrorKind::CommandNotFound(name.clone())
        } else {
            ErrorKind::FailedToExecuteCommand(name.clone(), error)
        };
        Ok(launch_failure(&context, kind))
    }
}

fn launch_failure<SE: ShellExtensions>(
    context: &ExecutionContext<'_, SE>,
    kind: ErrorKind,
) -> ExecutionResult {
    let error = Error::from(ErrorKind::BuiltinError(
        Box::new(Error::from(kind)),
        context.command_name.clone(),
    ));
    let _ = context.shell.display_error(&mut context.stderr(), &error);
    let mut result = ExecutionResult::from(brush_core::ExecutionExitCode::from(&error));
    let options = context.shell.options();
    if context.shell.is_subshell() || (!options.interactive && !options.exit_on_exec_fail) {
        result.next_control_flow = ExecutionControlFlow::ExitShell;
    }
    result
}
