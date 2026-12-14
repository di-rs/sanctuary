use std::collections::HashMap;
use std::io::Write as _;
use std::sync::OnceLock;

use brush_core::builtins::{
    Builtin, ContentOptions, ContentType, Invocation, ParseArgs, Registration, UsageError,
};
use brush_core::extensions::DefaultShellExtensions;
use brush_core::{CommandArg, Error, ExecutionContext, ExecutionResult};

type Entry = Registration<DefaultShellExtensions>;
static JOBS: OnceLock<Entry> = OnceLock::new();

pub fn register(builtins: &mut HashMap<String, Entry>) {
    if let Some(jobs) = builtins.get_mut("jobs") {
        let original = std::mem::replace(jobs, Entry::of::<Jobs>());
        JOBS.get_or_init(|| original);
    }
}

struct Jobs(Vec<CommandArg>);

fn original() -> Result<&'static Entry, Error> {
    JOBS.get()
        .ok_or_else(|| brush_core::ErrorKind::CommandNotFound("jobs".into()).into())
}

impl ParseArgs for Jobs {
    fn content(name: &str, kind: ContentType, options: &ContentOptions) -> Result<String, Error> {
        original()?.content(name, kind, options)
    }

    fn parse(invocation: Invocation<'_>) -> Result<Self, UsageError> {
        Ok(Self(invocation.into_args()))
    }
}

impl Builtin<DefaultShellExtensions> for Jobs {
    type Error = Error;

    async fn execute(
        mut self,
        context: ExecutionContext<'_, DefaultShellExtensions>,
    ) -> Result<ExecutionResult, Error> {
        if !self.0.is_empty() {
            self.0.insert(0, "jobs".into());
            return original()?.execute(context, self.0).await;
        }
        let mut stdout = context.stdout();
        for job in &context.shell.jobs().jobs {
            writeln!(
                stdout,
                "[{}]{} {}\t{}",
                job.id,
                job.annotation(),
                job.state,
                job.command_line
            )?;
        }
        Ok(ExecutionResult::success())
    }
}
