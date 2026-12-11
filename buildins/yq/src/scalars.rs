use cli_query::Json;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

// Keep the spelling of plain integers and mark merge keys before serde_yaml_ng
// resolves aliases. Its Number has fixed-width integer storage, and its Value
// does not distinguish quoted scalars from implicitly typed plain scalars.
fn integer_text(value: &str) -> Option<String> {
    if let Some((digits, radix)) = value
        .strip_prefix("0x")
        .map(|s| (s, 16))
        .or_else(|| value.strip_prefix("0o").map(|s| (s, 8)))
    {
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
            return None;
        }
        return num_bigint::BigUint::parse_bytes(digits.as_bytes(), radix).map(|v| v.to_string());
    }
    let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let digits = digits.trim_start_matches('0');
    Some(if digits.is_empty() {
        "0".to_owned()
    } else if value.starts_with('-') {
        format!("-{digits}")
    } else {
        digits.to_owned()
    })
}

// kislyuk/yq passes YAML floats to jq through Python's binary64 JSON encoder.
// Mapping keys keep that spelling even when jq displays the value differently.
fn float_text(value: &str) -> Option<String> {
    if !value.contains(['.', 'e', 'E'])
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || b".-+eE".contains(&b))
    {
        return None;
    }
    format_float(value.parse().ok()?)
}

fn format_float(float: f64) -> Option<String> {
    let text = serde_json::Number::from_f64(float)?.to_string();
    let exponent = format!("{float:e}");
    let (mantissa, power) = exponent.split_once('e')?;
    let power = power.parse::<i32>().ok()?;
    if (-4..16).contains(&power) {
        // Debug keeps the fractional digit of integral floats and signed zero.
        Some(format!("{float:?}"))
    } else {
        // Use the JSON encoder's shortest round-tripping mantissa when available.
        let significand = text.split_once(['e', 'E']).map_or(mantissa, |(m, _)| m);
        Some(format!("{significand}e{power:+03}"))
    }
}

enum Rewrite {
    Tag(String),
    Marker(String),
    Quote(String),
}

fn numeric_text(value: &str) -> Option<Rewrite> {
    if matches!(
        value,
        "true" | "True" | "TRUE" | "false" | "False" | "FALSE"
    ) {
        return Some(Rewrite::Marker(value.to_ascii_lowercase()));
    }
    if value.contains(['e', 'E']) && value.parse::<f64>().is_ok_and(f64::is_infinite) {
        return Some(Rewrite::Marker("nonfinite".to_owned()));
    }
    if let Some(number) = integer_text(value).or_else(|| float_text(value)) {
        return Some(Rewrite::Marker(number));
    }
    // These are plain strings under kislyuk/yq's YAML 1.2 grammar. The YAML
    // deserializer also accepts binary integers and signed radix prefixes.
    let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
    if ["0b", "0x", "0o"]
        .iter()
        .any(|prefix| digits.starts_with(prefix))
    {
        return Some(Rewrite::Quote(value.to_owned()));
    }
    None
}

// Explicit integer tags can select signed octal/hex and quoted digits.
fn tagged_integer(value: &str) -> Option<String> {
    let digits = value.replace('_', "");
    let unsigned = digits.strip_prefix(['-', '+']).unwrap_or(&digits);
    // kislyuk chooses the radix before Python trims whitespace for conversion.
    let number = if let Some(hex) = unsigned.strip_prefix("0x") {
        num_bigint::BigUint::parse_bytes(hex.trim_end().as_bytes(), 16)?.into()
    } else if let Some(octal) = unsigned.strip_prefix("0o") {
        num_bigint::BigUint::parse_bytes(octal.trim_end().as_bytes(), 8)?.into()
    } else {
        num_bigint::BigInt::parse_bytes(unsigned.trim().as_bytes(), 10)?
    };
    Some(
        if digits.starts_with('-') {
            std::ops::Neg::neg(number)
        } else {
            number
        }
        .to_string(),
    )
}

fn tagged_scalar(tag: &str, value: &str) -> Option<String> {
    match tag {
        "null" => Some("null".to_owned()),
        "merge" if value == "<<" => Some("merge".to_owned()),
        "bool" => match value.to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" => Some("true".to_owned()),
            "false" | "no" | "off" => Some("false".to_owned()),
            _ => None,
        },
        "int" => Some(tagged_integer(value).unwrap_or_else(|| "invalid-int".to_owned())),
        "float" => {
            let digits = value.trim().replace('_', "");
            format_float(digits.parse().ok()?)
        }
        _ => None,
    }
}

// LibYAML treats the colon after an alias key as the mapping delimiter. The
// event parser also permits a colon in an anchor name. Normalize only actual
// alias tokens so quoted strings and block scalar contents retain their bytes.
fn separate_alias_keys(source: &str) -> std::borrow::Cow<'_, str> {
    use granit_parser::{Scanner, StrInput, TokenType};
    if !source.contains('*') {
        return source.into();
    }
    let mut output = String::new();
    let mut last = 0;
    for token in Scanner::new(StrInput::new(source)).map_while(Result::ok) {
        if matches!(token.token_type(), TokenType::Alias { name, .. } if name.ends_with(':'))
            && let Some(range) = token.span().byte_range()
            && let Some(colon) = range.end.checked_sub(1)
            && let Some(part) = source.get(last..colon)
        {
            output.push_str(part);
            output.push(' ');
            last = colon;
        }
    }
    if output.is_empty() {
        return source.into();
    }
    output.push_str(source.get(last..).unwrap_or_default());
    output.into()
}

pub fn mark_scalars(input: &str) -> (String, String, crate::sources::Sources) {
    use granit_parser::{Event, Parser};
    const PREFIX: &str = "__sanctuary_yaml_";
    let normalized = separate_alias_keys(input);
    let source = normalized.as_ref();
    let mut sources = crate::sources::Sources::default();
    let mut occupied = HashSet::new();
    let mut reserve = |text: &str| {
        if let Some((suffix, _)) = text.strip_prefix(PREFIX).and_then(|v| v.split_once('_')) {
            occupied.insert(suffix.to_owned());
        }
    };
    let mut ranges = Vec::new();
    let mut anchors = HashMap::<usize, String>::new();
    // The value deserializer reports errors in document order, after earlier
    // valid documents have been emitted. Reserve a prefix absent from decoded
    // input values, including literal keys spelled using YAML escapes.
    for (event, span) in Parser::new_from_str(source).map_while(Result::ok) {
        sources.observe(&event);
        if let Some(local_tag) = event.tag().and_then(|t| t.suffix_in_namespace("!")) {
            reserve(&local_tag);
        }
        let (value, style, tag, anchor_id) = match event {
            Event::DocumentStart { .. } => {
                anchors.clear();
                continue;
            }
            Event::Alias { anchor_id, .. } => {
                if let Some(value) = anchors.get(&anchor_id)
                    && let Some(range) = span.byte_range()
                {
                    ranges.push((range, Rewrite::Marker(value.clone())));
                }
                continue;
            }
            Event::Scalar {
                value,
                style,
                tag,
                anchor_id,
                ..
            } => (value, style, tag, anchor_id),
            _ => continue,
        };
        reserve(&value);
        let core_tag = tag
            .as_ref()
            .and_then(|t| t.suffix_in_namespace("tag:yaml.org,2002:"));
        // A verbatim private tag preserves block scalar indentation and property order.
        if let Some(marker) = core_tag.as_deref().and_then(|t| tagged_scalar(t, &value))
            && let Some(range) = span.tag_span().and_then(|t| t.byte_range())
        {
            if anchor_id != 0 && marker != "null" {
                anchors.insert(anchor_id, marker.clone());
            }
            ranges.push((range, Rewrite::Tag(marker)));
            continue;
        }
        let rewrite = if tag.is_none() && style.is_plain() {
            if value == "<<" {
                Some(Rewrite::Marker("merge".to_owned()))
            } else {
                numeric_text(&value)
            }
        } else {
            None
        };
        if let Some(rewrite) = rewrite
            && let Some(range) = span.byte_range()
        {
            if anchor_id != 0
                && let Rewrite::Marker(text) = &rewrite
            {
                anchors.insert(anchor_id, text.clone());
            }
            ranges.push((range, rewrite));
        }
    }
    let mut suffix = 0usize;
    while occupied.contains(&suffix.to_string()) {
        suffix = suffix.saturating_add(1);
    }
    let prefix = format!("{PREFIX}{suffix}_");
    (rewrite_ranges(source, &prefix, ranges), prefix, sources)
}

fn rewrite_ranges(
    source: &str,
    prefix: &str,
    ranges: Vec<(std::ops::Range<usize>, Rewrite)>,
) -> String {
    let mut text = String::with_capacity(source.len());
    let mut last = 0;
    for (range, marker) in ranges {
        text.push_str(source.get(last..range.start).unwrap_or_default());
        let tag = matches!(marker, Rewrite::Tag(_));
        match marker {
            Rewrite::Tag(value) | Rewrite::Marker(value) => {
                if tag {
                    text.push_str("!<!");
                }
                text.push_str(prefix);
                if value == "null" {
                    text.push_str("key_");
                } else if value != "merge" {
                    // Equivalent numeric keys may have different spellings. Keep their
                    // order until both native and quoted keys have been reduced.
                    let _ = write!(text, "{}_", range.start);
                }
                text.push_str(&value);
                if tag {
                    text.push('>');
                }
            }
            Rewrite::Quote(value) => {
                text.push('\'');
                text.push_str(&value.replace('\'', "''"));
                text.push('\'');
            }
        }
        last = range.end;
    }
    text.push_str(source.get(last..).unwrap_or_default());
    text
}

fn marked<'a>(text: &'a str, prefix: &str) -> Result<Option<&'a str>, String> {
    let value = text
        .strip_prefix(prefix)
        .and_then(|s| s.split_once('_'))
        .map(|(_, v)| v);
    if value == Some("nonfinite") {
        return Err("non-finite YAML numbers cannot be represented in JSON".to_owned());
    }
    Ok(value)
}

// Python mappings compare a binary64 key with an integer by exact value. In
// particular, the integer represented by a large float can differ from its
// shortest printed decimal. Booleans share equality with zero and one.
fn key_identity(number: &str) -> String {
    match number {
        "false" => "0".to_owned(),
        "true" => "1".to_owned(),
        _ => {
            if number.contains(['.', 'e'])
                && let Ok(v) = number.parse::<f64>()
                && v.fract() == 0.0
            {
                if v == 0.0 {
                    return "0".to_owned();
                }
                return format!("{v:.0}");
            }
            number.to_owned()
        }
    }
}

pub fn restore_numbers(value: &mut Json, prefix: &str) -> Result<(), String> {
    match value {
        Json::String(text) => {
            if let Some(number) = marked(text, prefix)? {
                *value = match number {
                    "true" => Json::Bool(true),
                    "false" => Json::Bool(false),
                    _ => Json::from_number_str(number)?,
                };
            }
        }
        Json::Array(values) => {
            for item in values {
                restore_numbers(item, prefix)?;
            }
        }
        Json::Object(map) => {
            let mut first = HashMap::new();
            for (key, mut entry) in std::mem::take(map) {
                restore_numbers(&mut entry, prefix)?;
                let key = if let Some(number) = marked(&key, prefix)? {
                    first.entry(key_identity(number)).or_insert(key).clone()
                } else {
                    key
                };
                map.insert(key, entry);
            }
            // JSON stringification occurs after YAML typed-key reduction. A quoted
            // string and a number can produce the same JSON key at this final step.
            if !first.is_empty() {
                for (key, entry) in std::mem::take(map) {
                    let key = marked(&key, prefix)?.map(str::to_owned).unwrap_or(key);
                    map.insert(key, entry);
                }
            }
        }
        _ => {}
    }
    Ok(())
}
