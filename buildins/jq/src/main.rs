mod filter;
mod number;
mod value;
use clap::{ArgMatches, CommandFactory, FromArgMatches, Parser};
use cli_schema::Schema;
use filter::Filter;
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
    path::PathBuf,
    process::ExitCode,
};
use value::Json;

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The input, rendering and exit-status modes are independent jq options"
)]
struct Args {
    #[arg(long, num_args=2, allow_hyphen_values=true, value_names=["NAME","VALUE"], help="Bind a named string value")]
    arg: Vec<String>,
    #[arg(long, num_args=2, allow_hyphen_values=true, value_names=["NAME","JSON"], help="Bind a named JSON value")]
    argjson: Vec<String>,
    #[arg(short = 'r', long, help = "Write string results without JSON quoting")]
    raw_output: bool,
    #[arg(short = 'c', long, help = "Write compact JSON")]
    compact_output: bool,
    #[arg(short = 'R', long, help = "Read raw lines instead of JSON")]
    raw_input: bool,
    #[arg(
        short = 's',
        long,
        help = "Combine all inputs before applying the filter"
    )]
    slurp: bool,
    #[arg(short = 'n', long, help = "Run the filter once on null")]
    null_input: bool,
    #[arg(short = 'e', long, help = "Set exit status from the last output")]
    exit_status: bool,
    #[arg(short = 'S', long, help = "Sort keys in output objects")]
    sort_keys: bool,
    #[arg(short = 'M', long, help = "Disable output colors (the default)")]
    monochrome_output: bool,
    #[arg(
        default_value = ".",
        value_name = "FILTER",
        help = "Path, pipeline or supported jq filter"
    )]
    filter: String,
    #[arg(value_name = "FILE", help = "Inputs in order; read stdin by default")]
    files: Vec<PathBuf>,
}
struct Query<'a, W> {
    args: &'a Args,
    filter: Filter,
    output: W,
    last: Option<bool>,
    collected: Vec<Json>,
    raw: Vec<u8>,
}
impl<W: Write> Query<'_, W> {
    fn emit(&mut self, input: Json) -> Result<(), (u8, String)> {
        for mut item in self.filter.apply(input).map_err(|s| (5, s))? {
            self.last = Some(item.truth());
            if self.args.sort_keys {
                item.sort();
            }
            let result = if let (true, Json::String(s)) = (self.args.raw_output, &item) {
                self.output.write_all(s.as_bytes())
            } else if self.args.compact_output {
                serde_json::to_writer(&mut self.output, &item).map_err(io::Error::other)
            } else {
                serde_json::to_writer_pretty(&mut self.output, &item).map_err(io::Error::other)
            };
            result
                .and_then(|()| self.output.write_all(b"\n"))
                .map_err(|e| (2, e.to_string()))?;
        }
        Ok(())
    }
    fn input(&mut self, value: Json) -> Result<(), (u8, String)> {
        if self.args.slurp {
            self.collected.push(value);
            Ok(())
        } else {
            self.emit(value)
        }
    }
    fn read(&mut self, mut reader: impl BufRead) -> Result<(), (u8, String)> {
        if self.args.raw_input && self.args.slurp {
            reader
                .read_to_end(&mut self.raw)
                .map_err(|e| (2, e.to_string()))?;
            return Ok(());
        }
        if self.args.raw_input {
            for line in reader.split(b'\n') {
                self.input(Json::String(
                    String::from_utf8_lossy(&line.map_err(|e| (2, e.to_string()))?).into_owned(),
                ))?;
            }
        } else {
            for value in Json::stream(reader) {
                self.input(value.map_err(|e| (4, e.to_string()))?)?;
            }
        }
        Ok(())
    }
    fn run(&mut self) -> Result<u8, (u8, String)> {
        if self.args.null_input {
            self.emit(Json::Null)?;
        } else {
            for (_, input) in cli_input::named_inputs(&self.args.files) {
                self.read(input.map_err(|e| (2, e.to_string()))?)?;
            }
            if self.args.slurp {
                let value = if self.args.raw_input {
                    Json::String(String::from_utf8_lossy(&self.raw).into_owned())
                } else {
                    Json::Array(std::mem::take(&mut self.collected))
                };
                self.emit(value)?;
            }
        }
        self.output.flush().map_err(|e| (2, e.to_string()))?;
        Ok(if self.args.exit_status {
            self.last.map_or(4, |truth| u8::from(!truth))
        } else {
            0
        })
    }
}
fn bindings(args: &Args, matches: &ArgMatches) -> Result<HashMap<String, Json>, String> {
    let mut ordered = Vec::new();
    for (name, arguments) in [("arg", &args.arg), ("argjson", &args.argjson)] {
        if let Some(indices) = matches.indices_of(name) {
            for (index, pair) in indices.step_by(2).zip(arguments.as_chunks::<2>().0) {
                ordered.push((index, name, pair));
            }
        }
    }
    ordered.sort_unstable_by_key(|(index, _, _)| *index);
    let mut values = HashMap::new();
    for (_, name, [key, value]) in ordered {
        if let std::collections::hash_map::Entry::Vacant(slot) = values.entry(key.to_owned()) {
            slot.insert(if name == "arg" {
                Json::String(value.to_owned())
            } else {
                Json::parse(value).map_err(|e| e.to_string())?
            });
        }
    }
    Ok(values)
}
fn main() -> ExitCode {
    Args::run(|| {
        let matches = Args::command().get_matches();
        let args = Args::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
        let vars = match bindings(&args, &matches) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("jq: invalid argument: {e}");
                return ExitCode::from(2);
            }
        };
        let filter = match Filter::parse(&args.filter, &vars) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("jq: {e}");
                return ExitCode::from(3);
            }
        };
        let mut query = Query {
            filter,
            args: &args,
            output: io::BufWriter::new(io::stdout().lock()),
            last: None,
            collected: Vec::new(),
            raw: Vec::new(),
        };
        match query.run() {
            Ok(code) => ExitCode::from(code),
            Err((code, e)) => {
                eprintln!("jq: {e}");
                ExitCode::from(code)
            }
        }
    })
}
