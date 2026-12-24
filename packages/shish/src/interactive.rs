use std::io::Write as _;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use brush_core::{ExecutionExitCode, Shell, ShellValue, SourceInfo};
use brush_interactive::{
    InputBackend, InteractivePrompt, ReadResult, ReedlineInputBackend, ShellRef, UIOptions,
};

use crate::history;

pub async fn run(shell: Shell) -> anyhow::Result<u8> {
    let shared = Arc::new(tokio::sync::Mutex::new(shell));
    let mut editor = ReedlineInputBackend::new(&UIOptions::default(), &shared)?;
    shared.lock().await.start_interactive_session()?;
    let result = read_commands(&shared, &mut editor).await;
    let mut shell = shared.lock().await;
    shell.end_interactive_session()?;
    result?;
    if !shell.options().exit_after_one_command {
        writeln!(shell.stderr(), "exit")?;
    }
    if let Err(error) = history::save(&mut shell, None, true) {
        let _ = shell.display_error(&mut shell.stderr(), &error);
    }
    shell.on_exit().await?;
    Ok(shell.last_exit_status())
}

async fn read_commands(shared: &ShellRef, editor: &mut impl InputBackend) -> anyhow::Result<()> {
    loop {
        let prompt = {
            let mut shell = shared.lock().await;
            shell.check_for_completed_jobs()?;
            if run_prompt_commands(&mut shell).await? {
                return Ok(());
            }
            clear_interrupt(&shell);
            let prompt = InteractivePrompt {
                prompt: shell.compose_prompt().await?,
                alt_side_prompt: shell.compose_alt_side_prompt().await?,
                continuation_prompt: shell.compose_continuation_prompt().await?,
            };
            drop(shell);
            prompt
        };
        clear_interrupt(&*shared.lock().await);
        let input = editor.read_line(shared, prompt).await?;
        let mut shell = shared.lock().await;
        let line = match input {
            ReadResult::Eof => return Ok(()),
            ReadResult::Interrupted => {
                shell.set_last_exit_status(ExecutionExitCode::Interrupted.into());
                continue;
            }
            ReadResult::Input(line) => {
                let prompt = shell.compose_precmd_prompt().await?;
                if !prompt.is_empty() {
                    write!(shell.stderr(), "{prompt}")?;
                    shell.stderr().flush()?;
                }
                shell.add_to_history(line.trim_end_matches('\n'))?;
                line
            }
            ReadResult::BoundCommand(line) => line,
        };
        let done =
            execute(&mut shell, editor, line).await? || shell.options().exit_after_one_command;
        drop(shell);
        if done {
            return Ok(());
        }
    }
}

async fn execute(
    shell: &mut Shell,
    editor: &mut impl InputBackend,
    line: String,
) -> anyhow::Result<bool> {
    let buffer = editor.get_read_buffer();
    let editing = buffer.is_some();
    if let Some((text, cursor)) = buffer {
        shell.set_edit_buffer(text, cursor)?;
    }
    let count = line.lines().count().max(1);
    let params = shell.default_exec_params();
    let result = shell
        .run_string(line, &SourceInfo::from("main"), &params)
        .await;
    shell.increment_interactive_line_offset(count);
    if let Some((text, cursor)) = shell.pop_edit_buffer()? {
        editor.set_read_buffer(text, cursor);
    } else if editing {
        editor.set_read_buffer(String::new(), 0);
    }
    clear_interrupt(shell);
    match result {
        Ok(result) => Ok(result.is_exit()),
        Err(error) => {
            shell.display_error(&mut shell.stderr(), &error)?;
            Ok(false)
        }
    }
}

fn clear_interrupt(shell: &Shell) {
    if let Some(flag) = shell.interrupt_flag() {
        flag.store(false, Ordering::Relaxed);
    }
}

async fn run_prompt_commands(shell: &mut Shell) -> Result<bool, brush_core::Error> {
    let commands = match shell
        .env_var("PROMPT_COMMAND")
        .map(brush_core::ShellVariable::value)
    {
        Some(ShellValue::String(command)) => vec![command.clone()],
        Some(ShellValue::IndexedArray(array)) => array.values().cloned().collect(),
        _ => return Ok(false),
    };
    for command in commands {
        let status = shell.save_command_status();
        let params = shell.default_exec_params();
        let result = shell
            .run_string(command, &SourceInfo::from("PROMPT_COMMAND"), &params)
            .await?;
        if result.is_exit() {
            return Ok(true);
        }
        shell.restore_command_status(status);
    }
    Ok(false)
}
