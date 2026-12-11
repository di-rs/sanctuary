mod document;
mod scalars;
mod sources;

use clap::Parser;
use cli_query::{Filter, Json, QueryOutput, Render};
use cli_schema::Schema;
use serde::{Deserialize, de::DeserializeSeed};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent yq output and status flags"
)]
struct Args {
    #[arg(
        short = 'r',
        long,
        help = "Write output strings without surrounding JSON quotes"
    )]
    raw_output: bool,
    #[arg(short = 'c', long, help = "Write compact JSON output")]
    compact_output: bool,
    #[arg(
        short = 's',
        long,
        help = "Collect all documents in an array before evaluating the filter"
    )]
    slurp: bool,
    #[arg(short = 'S', long, help = "Sort object keys in the output")]
    sort_keys: bool,
    #[arg(short = 'e', long, help = "Use the last result to set the exit status")]
    exit_status: bool,
    #[arg(value_name = "FILTER", help = "jq-style expression to evaluate")]
    filter: String,
    #[arg(
        value_name = "FILE",
        help = "YAML files; read - or standard input if omitted"
    )]
    files: Vec<PathBuf>,
}

type Failure = (u8, String);

struct Query<'a, W> {
    args: &'a Args,
    filter: Filter,
    output: QueryOutput<W>,
    documents: Vec<Json>,
}

impl<W: Write> Query<'_, W> {
    fn emit(&mut self, value: Json) -> Result<(), Failure> {
        if let Some(error) = self
            .output
            .emit(&self.filter, value)
            .map_err(|e| (2, e.to_string()))?
        {
            eprintln!("yq: {error}");
        }
        Ok(())
    }
    fn read(&mut self, input: impl Read) -> Result<(), Failure> {
        let mut reader = BufReader::new(input);
        let mut first = String::new();
        loop {
            first.clear();
            if reader
                .read_line(&mut first)
                .map_err(|e| (1, e.to_string()))?
                == 0
            {
                return Ok(());
            }
            let line = first.trim();
            if !line.is_empty() && !line.starts_with('#') {
                break;
            }
        }
        reader
            .read_to_string(&mut first)
            .map_err(|e| (1, e.to_string()))?;
        let (source, prefix, sources) = scalars::mark_scalars(&first);
        let key = format!("{prefix}merge");
        let null_key = format!("{prefix}key_null");
        for (i, document) in serde_yaml_ng::Deserializer::from_str(&source).enumerate() {
            let value = document::Document {
                prefix: &prefix,
                null_key: &null_key,
                sources: &sources,
                node: sources.root(i),
            }
            .deserialize(document)
            .map_err(|e| (1, e.to_string()))?;
            let value = value.finish(&key).map_err(|s| (1, s.to_owned()))?;
            let mut value = Json::deserialize(value).map_err(|e| (1, e.to_string()))?;
            scalars::restore_numbers(&mut value, &prefix).map_err(|e| (1, e))?;
            if self.args.slurp {
                self.documents.push(value);
            } else {
                self.emit(value)?;
            }
        }
        Ok(())
    }
    fn run(&mut self) -> Result<u8, Failure> {
        if self.args.files.is_empty() {
            self.read(io::stdin().lock())?;
        }
        for path in &self.args.files {
            if path.as_os_str() == "-" {
                self.read(io::stdin().lock())?;
            } else {
                self.read(File::open(path).map_err(|e| (2, format!("{}: {e}", path.display())))?)?;
            }
        }
        if self.args.slurp {
            let docs = std::mem::take(&mut self.documents);
            self.emit(Json::Array(docs))?;
        }
        self.output
            .finish(self.args.exit_status)
            .map_err(|e| (2, e.to_string()))
    }
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let result = Filter::parse(&args.filter, &HashMap::new())
            .map_err(|e| (3, e))
            .and_then(|filter| {
                Query {
                    args: &args,
                    filter,
                    output: QueryOutput::new(
                        io::BufWriter::new(io::stdout().lock()),
                        Render {
                            raw_strings: args.raw_output,
                            compact: args.compact_output,
                            sort_keys: args.sort_keys,
                        },
                    ),
                    documents: Vec::new(),
                }
                .run()
            });
        match result {
            Ok(code) => ExitCode::from(code),
            Err((code, msg)) => {
                eprintln!("yq: {msg}");
                ExitCode::from(code)
            }
        }
    })
}
