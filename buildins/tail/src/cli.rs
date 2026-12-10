use clap::Parser;
use std::{path::PathBuf, str::FromStr};

use tail::TakeValue;

#[derive(Parser, Debug)]
#[command(author, version, about)]
/// Rust minimal `tail` implementation
#[derive(cli_schema::Schema)]
pub struct Cli {
    /// Input files; reads standard input when omitted or given as `-`
    #[arg(value_name = "FILES", default_value = "-")]
    pub files: Vec<PathBuf>,

    /// Number of lines
    #[arg(
        short('n'),
        long,
        value_name = "LINES",
        default_value = "10",
        allow_negative_numbers = true,
        value_parser(TakeValue::from_str)
    )]
    pub lines: TakeValue,

    /// Number of bytes
    #[arg(
        short('c'),
        long,
        value_name = "BYTES",
        conflicts_with("lines"),
        allow_negative_numbers = true,
        value_parser(TakeValue::from_str)
    )]
    pub bytes: Option<TakeValue>,

    /// Suppress header printing when multiple files provided
    #[arg(short('q'), long)]
    pub quiet: bool,
}
