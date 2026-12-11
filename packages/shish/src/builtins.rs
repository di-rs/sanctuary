//! Sanctuary utilities registered after Brush's defaults, replacing their entries.

use brush_core::builtins::{
    Builtin, ContentOptions, ContentType, Invocation, ParseArgs, UsageError,
};
use brush_core::{Error, ExecutionContext, ExecutionResult, ShellExtensions};

pub struct Status<const SUCCESS: bool>;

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
