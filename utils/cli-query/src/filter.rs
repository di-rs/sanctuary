use crate::value::Json;
use std::collections::HashMap;
type Result<T> = std::result::Result<T, String>;
enum Step {
    Key(String),
    Index(i64),
    Iter,
}
enum Builtin {
    Type,
    Length,
    Keys(bool),
    Values,
    Empty,
    Tostring,
    Tonumber,
}
pub struct Filter(Node);
enum Node {
    Path(Vec<(Step, bool)>),
    Constant(Json),
    Pipeline(Vec<Filter>),
    Comma(Vec<Filter>),
    Default(Box<Filter>, Box<Filter>),
    Equal(Box<Filter>, Box<Filter>, bool),
    Select(Box<Filter>),
    Map(Box<Filter>),
    Array(Box<Filter>),
    Builtin(Builtin),
}

fn split<'a>(source: &'a str, sep: &str) -> Result<Vec<&'a str>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut skip = 0;
    let mut depth = 0_usize;
    let mut quoted = false;
    let mut escaped = false;
    for (pos, ch) in source.char_indices() {
        if pos < skip {
            continue;
        }
        if quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quoted = false;
            }
            continue;
        }
        match ch {
            '"' => quoted = true,
            '(' | '[' | '{' => depth = depth.saturating_add(1),
            ')' | ']' | '}' => depth = depth.checked_sub(1).ok_or("unmatched delimiter")?,
            _ if depth == 0 && source.get(pos..).is_some_and(|tail| tail.starts_with(sep)) => {
                parts.push(
                    source
                        .get(start..pos)
                        .ok_or("invalid filter boundary")?
                        .trim(),
                );
                skip = pos.saturating_add(sep.len());
                start = skip;
            }
            _ => {}
        }
    }
    if quoted || depth != 0 {
        return Err("unterminated string or expression".into());
    }
    parts.push(source.get(start..).ok_or("invalid filter boundary")?.trim());
    Ok(parts)
}
fn string_part(s: &str) -> Result<(String, &str)> {
    let mut stream = serde_json::Deserializer::from_str(s).into_iter::<String>();
    let key = stream
        .next()
        .ok_or("expected a quoted field")?
        .map_err(|e| e.to_string())?;
    Ok((
        key,
        s.get(stream.byte_offset()..)
            .ok_or("invalid quoted field")?,
    ))
}
fn path(mut s: &str) -> Result<Vec<(Step, bool)>> {
    let mut steps = Vec::new();
    while !s.is_empty() {
        let step = if let Some(tail) = s.strip_prefix('.') {
            s = tail;
            if s.starts_with('.') {
                return Err("unsupported recursive descent".into());
            }
            if s.is_empty() || s.starts_with('[') {
                continue;
            }
            if s.starts_with('"') {
                let (key, rest) = string_part(s)?;
                s = rest;
                Step::Key(key)
            } else {
                let len = s
                    .bytes()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                    .count();
                if len == 0 {
                    return Err("invalid field name".into());
                }
                let (key, rest) = s.split_at_checked(len).ok_or("invalid field name")?;
                s = rest;
                Step::Key(key.to_owned())
            }
        } else if let Some(tail) = s.strip_prefix('[') {
            s = tail.trim_start();
            if let Some(rest) = s.strip_prefix(']') {
                s = rest;
                Step::Iter
            } else if s.starts_with('"') {
                let (key, rest) = string_part(s)?;
                s = rest
                    .trim_start()
                    .strip_prefix(']')
                    .ok_or("expected closing bracket")?;
                Step::Key(key)
            } else {
                let (idx, rest) = s.split_once(']').ok_or("expected closing bracket")?;
                s = rest;
                Step::Index(idx.trim().parse().map_err(|_| "invalid array index")?)
            }
        } else {
            return Err(format!("unsupported path segment {s}"));
        };
        let optional = s.starts_with('?');
        if optional {
            s = s.strip_prefix('?').unwrap_or(s);
        }
        steps.push((step, optional));
    }
    Ok(steps)
}

impl Filter {
    /// # Errors
    /// Reports unsupported or malformed filter syntax.
    pub fn parse(source: &str, vars: &HashMap<String, Json>) -> Result<Self> {
        Self::compile(source.trim(), 0, vars)
    }
    fn compile(s: &str, depth: u8, vars: &HashMap<String, Json>) -> Result<Self> {
        if depth >= 64 || s.is_empty() {
            return Err("filter is empty or too deeply nested".into());
        }
        let parse = |part: &str| Self::compile(part.trim(), depth.saturating_add(1), vars);
        for sep in ["|", ",", "//", "==", "!="] {
            let parts = split(s, sep)?;
            if parts.len() < 2 {
                continue;
            }
            let mut filters = parts.into_iter().map(parse).collect::<Result<Vec<_>>>()?;
            return Ok(Self(match sep {
                "|" => Node::Pipeline(filters),
                "," => Node::Comma(filters),
                _ => {
                    let right = filters.pop().ok_or("missing operand")?;
                    let left = filters.pop().ok_or("missing operand")?;
                    if !filters.is_empty() {
                        return Err("group multi-operand expressions in parentheses".into());
                    }
                    if sep == "//" {
                        Node::Default(Box::new(left), Box::new(right))
                    } else {
                        Node::Equal(Box::new(left), Box::new(right), sep == "==")
                    }
                }
            }));
        }
        if let Some(inner) = s.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            return parse(inner);
        }
        if let Some(inner) = s.strip_prefix("select(").and_then(|s| s.strip_suffix(')')) {
            return Ok(Self(Node::Select(Box::new(parse(inner)?))));
        }
        if let Some(inner) = s.strip_prefix("map(").and_then(|s| s.strip_suffix(')')) {
            return Ok(Self(Node::Map(Box::new(parse(inner)?))));
        }
        if let Some(name) = s.strip_prefix('$') {
            let val = vars
                .get(name)
                .ok_or_else(|| format!("undefined variable: {name}"))?;
            return Ok(Self(Node::Constant(val.clone())));
        }
        if s.starts_with('.') {
            return Ok(Self(Node::Path(path(s)?)));
        }
        if let Ok(value) = Json::parse(s) {
            return Ok(Self(Node::Constant(value)));
        }
        if let Some(inner) = s.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return Ok(Self(Node::Array(Box::new(parse(inner)?))));
        }
        let command = match s {
            "type" => Builtin::Type,
            "length" => Builtin::Length,
            "keys" => Builtin::Keys(true),
            "keys_unsorted" => Builtin::Keys(false),
            "empty" => Builtin::Empty,
            "values" => Builtin::Values,
            "tostring" => Builtin::Tostring,
            "tonumber" => Builtin::Tonumber,
            _ => return Err(format!("unsupported filter: {s}")),
        };
        Ok(Self(Node::Builtin(command)))
    }
    /// Collect all results of one filter invocation.
    ///
    /// # Errors
    /// Reports invalid operations on the supplied input value.
    pub fn apply(&self, input: Json) -> Result<Vec<Json>> {
        self.results(input).collect()
    }

    /// Yield each completed value in evaluation order and stop at the first error.
    pub fn results(&self, input: Json) -> impl Iterator<Item = Result<Json>> + '_ {
        let mut results = self.evaluate(input);
        let mut stopped = false;
        std::iter::from_fn(move || {
            if stopped {
                return None;
            }
            let item = results.next()?;
            stopped = item.is_err();
            Some(item)
        })
    }

    fn evaluate(&self, input: Json) -> Stream<'_> {
        match &self.0 {
            Node::Constant(value) => Box::new(std::iter::once(Ok(value.clone()))),
            Node::Path(steps) => walk(input, steps, |(step, optional), value| {
                match step.apply(value) {
                    Err(_) if *optional => Box::new(std::iter::empty()),
                    output => values(output),
                }
            }),
            Node::Pipeline(filters) => walk(input, filters, Self::evaluate),
            Node::Comma(filters) => Box::new(
                filters
                    .iter()
                    .flat_map(move |filter| filter.evaluate(input.clone())),
            ),
            Node::Default(left, right) => {
                let mut selected = left
                    .evaluate(input.clone())
                    .filter(|item| item.as_ref().map_or(true, Json::truth))
                    .peekable();
                if selected.peek().is_some() {
                    Box::new(selected)
                } else {
                    right.evaluate(input)
                }
            }
            Node::Equal(left, right, equal) => Box::new(right.evaluate(input.clone()).flat_map(
                move |rhs| -> Stream<'_> {
                    match rhs {
                        Ok(rhs) => {
                            Box::new(left.evaluate(input.clone()).map(move |lhs| {
                                lhs.map(|value| Json::Bool((value == rhs) == *equal))
                            }))
                        }
                        Err(error) => Box::new(std::iter::once(Err(error))),
                    }
                },
            )),
            Node::Select(predicate) => Box::new(predicate.evaluate(input.clone()).filter_map(
                move |item| match item {
                    Ok(value) if value.truth() => Some(Ok(input.clone())),
                    Ok(_) => None,
                    Err(error) => Some(Err(error)),
                },
            )),
            Node::Array(filter) => Box::new(std::iter::once(filter.apply(input).map(Json::Array))),
            Node::Map(filter) => {
                let array = input.members().and_then(|members| {
                    members
                        .into_iter()
                        .flat_map(|value| filter.evaluate(value))
                        .collect::<Result<Vec<_>>>()
                        .map(Json::Array)
                });
                Box::new(std::iter::once(array))
            }
            Node::Builtin(command) => values(command.apply(input)),
        }
    }
}

type Stream<'a> = Box<dyn Iterator<Item = Result<Json>> + 'a>;

fn values(output: Result<Vec<Json>>) -> Stream<'static> {
    match output {
        Ok(values) => Box::new(values.into_iter().map(Ok)),
        Err(error) => Box::new(std::iter::once(Err(error))),
    }
}

// One iterator per active stage keeps flat paths and pipelines off the call stack.
fn walk<'a, T>(
    input: Json,
    stages: &'a [T],
    evaluate: impl Fn(&'a T, Json) -> Stream<'a> + 'a,
) -> Stream<'a> {
    let mut pending: Vec<Stream<'a>> = vec![Box::new(std::iter::once(Ok(input)))];
    Box::new(std::iter::from_fn(move || {
        loop {
            let stage = pending.len().checked_sub(1)?;
            match pending.last_mut()?.next() {
                Some(Ok(value)) => match stages.get(stage) {
                    Some(next) => pending.push(evaluate(next, value)),
                    None => return Some(Ok(value)),
                },
                Some(Err(error)) => return Some(Err(error)),
                None => {
                    pending.pop();
                }
            }
        }
    }))
}
impl Step {
    fn apply(&self, input: Json) -> Result<Vec<Json>> {
        let item = match (self, input) {
            (Self::Iter, v) => return v.members(),
            (Self::Key(k), Json::Object(mut map)) => map.shift_remove(k).unwrap_or(Json::Null),
            (Self::Index(n), Json::Array(mut arr)) => {
                let index = if *n < 0 {
                    usize::try_from(n.unsigned_abs())
                        .ok()
                        .and_then(|v| arr.len().checked_sub(v))
                } else {
                    usize::try_from(*n).ok()
                };
                index
                    .filter(|&i| i < arr.len())
                    .map_or(Json::Null, |i| arr.swap_remove(i))
            }
            (_, Json::Null) => Json::Null,
            (_, v) => return Err(format!("cannot index {}", v.kind())),
        };
        Ok(vec![item])
    }
}
impl Builtin {
    fn apply(&self, input: Json) -> Result<Vec<Json>> {
        let out = match self {
            Self::Empty => return Ok(Vec::new()),
            Self::Values if matches!(input, Json::Null) => return Ok(Vec::new()),
            Self::Values => input,
            Self::Type => Json::String(input.kind().into()),
            Self::Length => match input {
                Json::Number(n) => Json::Number(n.absolute()),
                Json::Null => Json::Number(0.into()),
                Json::Bool(_) => return Err("boolean has no length".into()),
                Json::String(v) => Json::Number(v.chars().count().into()),
                Json::Array(v) => Json::Number(v.len().into()),
                Json::Object(v) => Json::Number(v.len().into()),
            },
            Self::Keys(sorted) => match input {
                Json::Object(map) => {
                    let mut keys = map.into_keys().collect::<Vec<_>>();
                    if *sorted {
                        keys.sort_unstable();
                    }
                    Json::Array(keys.into_iter().map(Json::String).collect())
                }
                Json::Array(a) => {
                    Json::Array((0..a.len()).map(|n| Json::Number(n.into())).collect())
                }
                other => return Err(format!("{} has no keys", other.kind())),
            },
            Self::Tostring => match input {
                Json::String(_) => input,
                other => Json::String(serde_json::to_string(&other).map_err(|e| e.to_string())?),
            },
            Self::Tonumber => match input {
                Json::Number(_) => input,
                Json::String(v) => Json::from_number_str(&v)?,
                other => return Err(format!("cannot convert {} to number", other.kind())),
            },
        };
        Ok(vec![out])
    }
}
