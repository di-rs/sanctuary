use clap::Parser;
use cli_query::{Filter, Json, Render};
use cli_schema::Schema;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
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

// serde_yaml_ng resolves aliases and scalar values, but its Value drops scalar style.
// Identify merge scalars before deserialization. Reserve a spelling absent from all
// decoded input scalars so a literal key (including an escaped spelling) cannot collide.
fn mark_merges(source: &str) -> (String, String) {
    use granit_parser::{Event, Parser};
    const PREFIX: &str = "__sanctuary_yaml_merge_";
    let mut occupied = HashSet::new();
    let mut ranges = Vec::new();
    // The value deserializer reports malformed input in document order, after
    // earlier valid documents have been emitted.
    for (event, span) in Parser::new_from_str(source).map_while(Result::ok) {
        if let Event::Scalar {
            value, style, tag, ..
        } = event
        {
            if let Some(suffix) = value.strip_prefix(PREFIX) {
                occupied.insert(suffix.to_owned());
            }
            if value == "<<"
                && tag.as_ref().map_or_else(
                    || style.is_plain(),
                    |t| t.suffix_in_namespace("tag:yaml.org,2002:").as_deref() == Some("merge"),
                )
                && let Some(range) = span.byte_range()
            {
                ranges.push(range);
            }
        }
    }
    let mut suffix = 0usize;
    while occupied.contains(&suffix.to_string()) {
        suffix = suffix.saturating_add(1);
    }
    let key = format!("{PREFIX}{suffix}");
    let mut text = String::with_capacity(source.len());
    let mut last = 0;
    for range in ranges {
        text.push_str(source.get(last..range.start).unwrap_or_default());
        text.push_str(&key);
        last = range.end;
    }
    text.push_str(source.get(last..).unwrap_or_default());
    (text, key)
}

fn merged(value: serde_yaml_ng::Value, key: &str) -> Result<serde_yaml_ng::Value, &'static str> {
    use serde_yaml_ng::{Mapping, Value};
    Ok(match value {
        Value::Mapping(mut map) => {
            let base = map.shift_remove(key);
            let mut ordered = Mapping::new();
            if let Some(base) = base {
                let sources = match base {
                    Value::Sequence(v) => v,
                    v => vec![v],
                };
                for donor in sources.into_iter().rev() {
                    let Value::Mapping(items) = merged(donor, key)? else {
                        return Err("a merge source must be a mapping");
                    };
                    ordered.extend(items);
                }
            }
            for (k, v) in map {
                ordered.insert(k, merged(v, key)?);
            }
            Value::Mapping(ordered)
        }
        Value::Sequence(v) => Value::Sequence(
            v.into_iter()
                .map(|item| merged(item, key))
                .collect::<Result<_, _>>()?,
        ),
        Value::String(s) if s == key => Value::String("<<".into()),
        v => v,
    })
}

type Failure = (u8, String);

struct Query<'a, W> {
    args: &'a Args,
    filter: Filter,
    output: W,
    documents: Vec<Json>,
    last: Option<bool>,
}

impl<W: Write> Query<'_, W> {
    fn emit(&mut self, value: Json) -> Result<(), Failure> {
        let render = Render {
            raw_strings: self.args.raw_output,
            compact: self.args.compact_output,
            sort_keys: self.args.sort_keys,
        };
        for result in self.filter.apply(value).map_err(|e| (5, e))? {
            self.last = Some(result.truth());
            render
                .line(result, &mut self.output)
                .map_err(|e| (2, e.to_string()))?;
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
        let (source, key) = mark_merges(&first);
        for document in serde_yaml_ng::Deserializer::from_str(&source) {
            let value =
                serde_yaml_ng::Value::deserialize(document).map_err(|e| (1, e.to_string()))?;
            let value = merged(value, &key).map_err(|s| (1, s.to_owned()))?;
            let value = Json::deserialize(value).map_err(|e| (1, e.to_string()))?;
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
        self.output.flush().map_err(|e| (2, e.to_string()))?;
        Ok(if self.args.exit_status {
            self.last.map_or(4, |v| u8::from(!v))
        } else {
            0
        })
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
                    output: io::BufWriter::new(io::stdout().lock()),
                    documents: Vec::new(),
                    last: None,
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
