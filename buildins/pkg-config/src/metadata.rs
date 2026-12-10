use std::{
    cmp::Ordering,
    collections::HashMap,
    env, fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Requirement {
    pub name: String,
    pub relation: Option<(String, String)>,
}
pub struct Package {
    pub fields: HashMap<String, String>,
    pub variables: HashMap<String, String>,
}

pub fn requirements(text: &str) -> io::Result<Vec<Requirement>> {
    let mut chars = text.char_indices().peekable();
    let mut items = Vec::new();
    while let Some((start, c)) = chars.next() {
        if c.is_whitespace() || c == ',' {
            continue;
        }
        let is_op = |c: char| matches!(c, '<' | '>' | '=' | '!');
        let op = is_op(c);
        while chars
            .peek()
            .is_some_and(|(_, next)| !next.is_whitespace() && *next != ',' && is_op(*next) == op)
        {
            chars.next();
        }
        let end = chars.peek().map_or(text.len(), |(index, _)| *index);
        items.push(
            text.get(start..end)
                .ok_or_else(|| io::Error::other("invalid package requirement"))?,
        );
    }
    let mut words = items.into_iter().peekable();
    let mut out = Vec::new();
    while let Some(name) = words.next() {
        let relation = if words
            .peek()
            .is_some_and(|word| matches!(*word, "=" | ">" | "<" | ">=" | "<=" | "!="))
        {
            let op = words
                .next()
                .ok_or_else(|| io::Error::other("missing comparison"))?;
            Some((
                op.to_owned(),
                words
                    .next()
                    .ok_or_else(|| io::Error::other("missing required version"))?
                    .to_owned(),
            ))
        } else {
            None
        };
        out.push(Requirement {
            name: name.to_owned(),
            relation,
        });
    }
    Ok(out)
}

fn chunk(value: &str) -> (&str, &str) {
    let v = value.trim_start_matches(|c: char| !c.is_ascii_alphanumeric() && c != '~');
    if v.is_empty() {
        return ("", "");
    }
    let is_numeric = v.starts_with(|c: char| c.is_ascii_digit());
    let len = if v.starts_with('~') {
        1
    } else {
        v.bytes()
            .take_while(|b| {
                if is_numeric {
                    b.is_ascii_digit()
                } else {
                    b.is_ascii_alphabetic()
                }
            })
            .count()
    };
    v.split_at(len)
}

pub fn version_cmp(mut a: &str, mut b: &str) -> Ordering {
    loop {
        let (left, rest_a) = chunk(a);
        let (right, rest_b) = chunk(b);
        if left.is_empty() && right.is_empty() {
            return Ordering::Equal;
        }
        let result = if left == "~" || right == "~" {
            (right == "~").cmp(&(left == "~"))
        } else if left.is_empty() || right.is_empty() {
            right.is_empty().cmp(&left.is_empty())
        } else {
            let digits = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
            match (digits(left), digits(right)) {
                (true, true) => {
                    let x = left.trim_start_matches('0');
                    let y = right.trim_start_matches('0');
                    x.len().cmp(&y.len()).then_with(|| x.cmp(y))
                }
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => left.cmp(right),
            }
        };
        if result != Ordering::Equal {
            return result;
        }
        a = rest_a;
        b = rest_b;
    }
}

pub fn satisfies(version: &str, op: &str, expected: &str) -> bool {
    let order = version_cmp(version, expected);
    match op {
        "=" => order.is_eq(),
        "!=" => !order.is_eq(),
        ">=" => !order.is_lt(),
        "<=" => !order.is_gt(),
        ">" => order.is_gt(),
        "<" => order.is_lt(),
        _ => false,
    }
}

fn expand(mut value: &str, vars: &HashMap<String, String>) -> io::Result<String> {
    let mut out = String::new();
    while let Some((prefix, rest)) = value.split_once("${") {
        let (name, tail) = rest
            .split_once('}')
            .ok_or_else(|| io::Error::other("unterminated package variable"))?;
        out.push_str(prefix);
        if let Some(data) = vars.get(name) {
            out.push_str(data);
        }
        if out.len() > 1024 * 1024 {
            return Err(io::Error::other(
                "package variable expansion exceeds one MiB",
            ));
        }
        value = tail;
    }
    out.push_str(value);
    Ok(out)
}

fn directories() -> Vec<PathBuf> {
    let mut paths: Vec<_> = env::var_os("PKG_CONFIG_PATH")
        .iter()
        .flat_map(env::split_paths)
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    if let Some(extra) = env::var_os("PKG_CONFIG_LIBDIR") {
        paths.extend(env::split_paths(&extra).filter(|p| !p.as_os_str().is_empty()));
    } else {
        paths.extend([
            PathBuf::from("/usr/local/lib/pkgconfig"),
            PathBuf::from("/usr/local/share/pkgconfig"),
            PathBuf::from(format!(
                "/usr/lib/{}-linux-gnu/pkgconfig",
                env::consts::ARCH
            )),
            PathBuf::from("/usr/lib/pkgconfig"),
            PathBuf::from("/usr/share/pkgconfig"),
        ]);
    }
    paths
}

pub fn load(name: &str) -> io::Result<Package> {
    let path = if Path::new(name).extension().is_some_and(|v| v == "pc") {
        PathBuf::from(name)
    } else {
        if name.contains('/') {
            return Err(io::Error::other("expected a module name or a .pc path"));
        }
        directories()
            .into_iter()
            .map(|dir| dir.join(format!("{name}.pc")))
            .find(|p| p.is_file())
            .ok_or_else(|| io::Error::other(format!("package {name} not found")))?
    };
    let text = fs::read_to_string(&path)?;
    let mut variables = HashMap::from([(
        "pcfiledir".to_owned(),
        path.parent()
            .unwrap_or_else(|| Path::new("."))
            .display()
            .to_string(),
    )]);
    let mut fields = HashMap::new();
    for row in text.replace("\\\r\n", "").replace("\\\n", "").lines() {
        let line = row.split('#').next().unwrap_or("").trim();
        let Some((i, delimiter)) = line.char_indices().find(|(_, c)| matches!(*c, '=' | ':'))
        else {
            continue;
        };
        let (key, value) = line.split_at(i);
        let value = value
            .get(1..)
            .ok_or_else(|| io::Error::other("invalid metadata line"))?
            .trim();
        let data = expand(value, &variables)?;
        if delimiter == '=' {
            variables.insert(key.trim().to_owned(), data);
        } else {
            fields.insert(key.trim().to_owned(), data);
        }
    }
    for field in ["Name", "Description", "Version"] {
        if !fields.contains_key(field) {
            return Err(io::Error::other(format!(
                "{}: missing {field}",
                path.display()
            )));
        }
    }
    Ok(Package { fields, variables })
}
