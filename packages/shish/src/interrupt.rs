use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::{BorrowedFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use brush_core::builtins::{
    Builtin, ContentOptions, ContentType, Invocation, ParseArgs, Registration, UsageError,
};
use brush_core::extensions::{DefaultShellExtensions, ShellExtensions};
use brush_core::openfiles::{OpenFile, Stream};
use brush_core::sys::poll::poll_for_input;
use brush_core::traps::TrapSignal;
use brush_core::{CommandArg, Error, ExecutionContext, ExecutionExitCode, ExecutionResult, Shell};

type Entry = Registration<DefaultShellExtensions>;
static BLOCKING: OnceLock<HashMap<&str, Entry>> = OnceLock::new();
static WATCHING: AtomicBool = AtomicBool::new(false);
const CHECK_INTERVAL: Duration = Duration::from_millis(50);
const CTRL_C: u8 = 3;

pub fn watch(shell: &mut Shell) -> io::Result<()> {
    let flag = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&flag))?;
    shell.set_interrupt_flag(Some(flag));
    WATCHING.store(true, Ordering::Relaxed);
    Ok(())
}

pub fn clear(shell: &Shell) {
    if let Some(flag) = shell.interrupt_flag() {
        flag.store(false, Ordering::Relaxed);
    }
}

pub fn is_background<SE: ShellExtensions>(shell: &Shell<SE>) -> bool {
    WATCHING.load(Ordering::Relaxed) && shell.interrupt_flag().is_none()
}

pub fn register(builtins: &mut HashMap<String, Entry>) {
    let originals = ["read", "wait"].into_iter().filter_map(|name| {
        let builtin = builtins.get_mut(name)?;
        Some((
            name,
            std::mem::replace(builtin, Entry::of::<Interruptible>()),
        ))
    });
    let originals = originals.collect();
    BLOCKING.get_or_init(|| originals);
}

struct Interruptible {
    original: &'static Entry,
    args: Vec<CommandArg>,
}

fn original(name: &str) -> Result<&'static Entry, Error> {
    BLOCKING
        .get()
        .and_then(|builtins| builtins.get(name))
        .ok_or_else(|| brush_core::ErrorKind::CommandNotFound(name.into()).into())
}

impl ParseArgs for Interruptible {
    fn content(name: &str, kind: ContentType, options: &ContentOptions) -> Result<String, Error> {
        original(name)?.content(name, kind, options)
    }

    fn parse(invocation: Invocation<'_>) -> Result<Self, UsageError> {
        let name = invocation.name().to_owned();
        let mut args = invocation.into_args();
        args.insert(0, name.as_str().into());
        Ok(Self {
            original: original(&name).map_err(|error| UsageError::new(error.to_string()))?,
            args,
        })
    }
}

impl Builtin<DefaultShellExtensions> for Interruptible {
    type Error = Error;

    async fn execute(
        self,
        mut context: ExecutionContext<'_, DefaultShellExtensions>,
    ) -> Result<ExecutionResult, Error> {
        let ignored = ignores_interrupts(context.shell);
        let Some(flag) = context.shell.interrupt_flag() else {
            return self.original.execute(context, self.args).await;
        };
        let inputs: Vec<_> = context
            .iter_fds()
            .filter(|(_, file)| can_block(file))
            .collect();
        for (fd, file) in inputs {
            let input = Input {
                file,
                flag: Arc::clone(&flag),
                ignored,
            };
            context.params.set_fd(fd, OpenFile::Stream(Box::new(input)));
        }
        tokio::select! {
            result = self.original.execute(context, self.args) => result,
            () = interrupted(&flag), if !ignored => Ok(ExecutionExitCode::Interrupted.into()),
        }
    }
}

fn ignores_interrupts(shell: &Shell) -> bool {
    TrapSignal::try_from("INT")
        .ok()
        .and_then(|signal| shell.traps().get_handler(signal))
        .is_some_and(|handler| handler.command.is_empty())
}

fn can_block(file: &OpenFile) -> bool {
    match file {
        OpenFile::File(file) => file.metadata().is_ok_and(|metadata| !metadata.is_file()),
        OpenFile::Stdin(_) | OpenFile::PipeReader(_) => true,
        _ => false,
    }
}

async fn interrupted(flag: &AtomicBool) {
    while !flag.load(Ordering::Relaxed) {
        tokio::time::sleep(CHECK_INTERVAL).await;
    }
}

struct Input {
    file: OpenFile,
    flag: Arc<AtomicBool>,
    ignored: bool,
}

impl Read for Input {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.ignored || !self.flag.load(Ordering::Relaxed) {
            if !poll_for_input(&self.file, CHECK_INTERVAL)? {
                continue;
            }
            let count = self.file.read(buffer)?;
            // `read` turns off terminal signals, so Ctrl+C arrives as a byte.
            if !self.file.is_terminal() || !buffer.iter().take(count).any(|byte| *byte == CTRL_C) {
                return Ok(count);
            }
            if !self.ignored {
                self.flag.store(true, Ordering::Relaxed);
                return Ok(count);
            }
            let typed = buffer.iter().take(count).copied();
            let kept: Vec<_> = typed.filter(|byte| *byte != CTRL_C).collect();
            if !kept.is_empty() {
                for (slot, byte) in buffer.iter_mut().zip(&kept) {
                    *slot = *byte;
                }
                return Ok(kept.len());
            }
        }
        Ok(0)
    }
}

impl Write for Input {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.file.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Stream for Input {
    fn clone_box(&self) -> Box<dyn Stream> {
        Box::new(Self {
            file: self.file.clone(),
            flag: Arc::clone(&self.flag),
            ignored: self.ignored,
        })
    }

    fn try_clone_to_owned(&self) -> Result<OwnedFd, Error> {
        Ok(self.file.try_borrow_as_fd()?.try_clone_to_owned()?)
    }

    fn try_borrow_as_fd(&self) -> Result<BorrowedFd<'_>, Error> {
        self.file.try_borrow_as_fd()
    }

    fn is_terminal(&self) -> bool {
        self.file.is_terminal()
    }
}
