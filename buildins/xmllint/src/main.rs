use clap::Parser;
use cli_schema::Schema;
use quick_xml::{
    Reader, XmlVersion,
    escape::resolve_predefined_entity,
    events::{BytesStart, Event},
};
use std::{
    error::Error,
    fs,
    io::{self, Read},
    path::PathBuf,
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        long,
        required_unless_present = "xpath",
        help = "Check a document without printing the result"
    )]
    noout: bool,
    #[arg(
        long,
        value_name = "EXPR",
        help = "Evaluate count(), string() or boolean() for a simple XML path"
    )]
    xpath: Option<String>,
    #[arg(
        required = true,
        value_name = "FILE",
        help = "UTF-8 XML files or - for standard input"
    )]
    files: Vec<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Function {
    Count,
    String,
    Boolean,
}

const fn name_start(c: char) -> bool {
    matches!(c, 'A'..='Z'|'a'..='z'|'_'|'\u{C0}'..='\u{D6}'|'\u{D8}'..='\u{F6}'|'\u{F8}'..='\u{2FF}'|'\u{370}'..='\u{37D}'|'\u{37F}'..='\u{1FFF}'|'\u{200C}'..='\u{200D}'|'\u{2070}'..='\u{218F}'|'\u{2C00}'..='\u{2FEF}'|'\u{3001}'..='\u{D7FF}'|'\u{F900}'..='\u{FDCF}'|'\u{FDF0}'..='\u{FFFD}'|'\u{10000}'..='\u{EFFFF}')
}

fn valid_name(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(name_start) && c.all(|c| {
        name_start(c)
            || matches!(c,'-'|'.'|'0'..='9'|'\u{B7}'|'\u{300}'..='\u{36F}'|'\u{203F}'..='\u{2040}')
    })
}

struct Query<'a> {
    function: Function,
    parts: Vec<&'a str>,
    descendant: bool,
    attr: Option<&'a str>,
}

impl<'a> Query<'a> {
    fn parse(input: &'a str) -> Result<Self> {
        let (call, arg) = input
            .trim()
            .split_once('(')
            .ok_or("expected a scalar XPath function")?;
        let function = match call.trim() {
            "count" => Function::Count,
            "string" => Function::String,
            "boolean" => Function::Boolean,
            _ => return Err("unsupported XPath function".into()),
        };
        let path = arg
            .strip_suffix(')')
            .ok_or("unterminated XPath function")?
            .trim();
        let (descendant, steps) = if let Some(p) = path.strip_prefix("//") {
            (true, p)
        } else {
            (
                false,
                path.strip_prefix('/').ok_or("expected an absolute path")?,
            )
        };
        let mut parts: Vec<_> = steps.split('/').collect();
        let attr = parts.last().and_then(|p| p.strip_prefix('@'));
        if attr.is_some() {
            parts.pop();
        }
        if parts.is_empty()
            || !parts.iter().all(|s| *s == "*" || valid_name(s))
            || attr.is_some_and(|s| !valid_name(s))
        {
            return Err("unsupported XPath step".into());
        }
        Ok(Self {
            function,
            parts,
            descendant,
            attr,
        })
    }
    fn matches(&self, stack: &[String]) -> bool {
        if stack.len() < self.parts.len() || (!self.descendant && stack.len() != self.parts.len()) {
            return false;
        }
        stack
            .iter()
            .rev()
            .zip(self.parts.iter().rev())
            .all(|(a, b)| *b == "*" || a == b)
    }
}

const XML_SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

fn declaration_value<'a>(input: &mut &'a str, name: &str) -> Option<&'a str> {
    let field = input.strip_prefix(XML_SPACE)?.trim_start_matches(XML_SPACE);
    let value = field
        .strip_prefix(name)?
        .trim_start_matches(XML_SPACE)
        .strip_prefix('=')?
        .trim_start_matches(XML_SPACE);
    let quote = value.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let (value, rest) = value.strip_prefix(quote)?.split_once(quote)?;
    *input = rest;
    Some(value)
}

fn valid_declaration(declaration: &str) -> bool {
    let Some(mut fields) = declaration.strip_prefix("xml") else {
        return false;
    };
    declaration_value(&mut fields, "version") == Some("1.0")
        && declaration_value(&mut fields, "encoding")
            .is_none_or(|v| v.eq_ignore_ascii_case("utf-8"))
        && declaration_value(&mut fields, "standalone").is_none_or(|v| matches!(v, "yes" | "no"))
        && fields.trim_start_matches(XML_SPACE).is_empty()
}

#[derive(Default)]
struct Document<'a> {
    query: Option<&'a Query<'a>>,
    stack: Vec<String>,
    roots: usize,
    matches: usize,
    collecting: Option<usize>,
    value: String,
}

impl Document<'_> {
    fn open(&mut self, tag: &BytesStart<'_>) -> Result<()> {
        let name = tag.name().into_inner();
        if !valid_name(name) {
            return Err("expected a namespace-free XML element name".into());
        }
        if self.stack.is_empty() {
            self.roots = self.roots.saturating_add(1);
            if self.roots > 1 {
                return Err("multiple document elements".into());
            }
        }
        self.stack.push(name.to_owned());
        let selected = self.query.filter(|q| q.matches(&self.stack));
        let mut attribute = None;
        for attr in tag.attributes() {
            let attr = attr?;
            let key = attr.key.into_inner();
            if !valid_name(key) || key == "xmlns" {
                return Err("namespaces are outside the supported XML profile".into());
            }
            if attr.value.contains('<') {
                return Err("unescaped less-than in attribute".into());
            }
            let val = attr.normalized_value(XmlVersion::Explicit1_0)?;
            if selected.is_some_and(|q| q.attr == Some(key)) {
                attribute = Some(val.into_owned());
            }
        }
        if let Some(q) = selected.filter(|q| q.attr.is_none() || attribute.is_some()) {
            if self.matches == 0 && q.function == Function::String {
                if let Some(value) = attribute {
                    self.value = value;
                } else {
                    self.collecting = Some(self.stack.len());
                }
            }
            self.matches = self.matches.saturating_add(1);
        }
        Ok(())
    }
    fn close(&mut self) {
        if self.collecting == Some(self.stack.len()) {
            self.collecting = None;
        }
        self.stack.pop();
    }
    fn text(&mut self, value: &str) -> Result<()> {
        if self.stack.is_empty() && !value.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
            return Err("unexpected text outside the document element".into());
        }
        if self.collecting.is_some() {
            self.value.push_str(value);
        }
        Ok(())
    }
    fn evaluate(input: &str, query: Option<&Query<'_>>) -> Result<Option<String>> {
        let input = input.strip_prefix('\u{feff}').unwrap_or(input);
        if !input.chars().all(xml_character) {
            return Err("invalid XML character".into());
        }
        let mut reader = Reader::from_str(input);
        reader.config_mut().check_comments = true;
        let mut doc = Document {
            query,
            ..Default::default()
        };
        loop {
            let first = reader.buffer_position() == 0;
            match reader.read_event()? {
                Event::Start(t) => doc.open(&t)?,
                Event::Empty(t) => {
                    doc.open(&t)?;
                    doc.close();
                }
                Event::End(_) => doc.close(),
                Event::Text(t) if t.contains("]]>") => {
                    return Err("unexpected ]]> in character data".into());
                }
                Event::Text(t) => doc.text(&t.xml_content(XmlVersion::Explicit1_0))?,
                Event::CData(t) => {
                    if doc.stack.is_empty() {
                        return Err("CDATA outside document element".into());
                    }
                    doc.text(&t.xml_content(XmlVersion::Explicit1_0))?;
                }
                Event::GeneralRef(r) => {
                    if doc.stack.is_empty() {
                        return Err("reference outside document element".into());
                    }
                    if let Some(c) = r.resolve_char_ref()? {
                        if !xml_character(c) {
                            return Err("invalid character reference".into());
                        }
                        doc.text(c.encode_utf8(&mut [0; 4]))?;
                    } else {
                        doc.text(resolve_predefined_entity(&r).ok_or("unresolved XML entity")?)?;
                    }
                }
                Event::Decl(d) => {
                    if !first || !valid_declaration(&d) {
                        return Err("expected an initial UTF-8 XML 1.0 declaration".into());
                    }
                }
                Event::DocType(_) => {
                    return Err("document type declarations are unsupported".into());
                }
                Event::PI(instruction)
                    if !valid_name(instruction.target())
                        || instruction.target().eq_ignore_ascii_case("xml") =>
                {
                    return Err("invalid processing instruction target".into());
                }
                Event::Comment(_) | Event::PI(_) => (),
                Event::Eof => break,
            }
        }
        if doc.roots != 1 || !doc.stack.is_empty() {
            return Err("incomplete document".into());
        }
        Ok(query.map(|q| match q.function {
            Function::Count => doc.matches.to_string(),
            Function::Boolean => (doc.matches != 0).to_string(),
            Function::String => doc.value,
        }))
    }
}

const fn xml_character(c: char) -> bool {
    matches!(c,'\t'|'\r'|'\n'|'\u{20}'..='\u{D7FF}'|'\u{E000}'..='\u{FFFD}'|'\u{10000}'..='\u{10FFFF}')
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let query = match args.xpath.as_deref().map(Query::parse).transpose() {
            Ok(q) => q,
            Err(e) => {
                eprintln!("xmllint: {e}");
                return ExitCode::from(10);
            }
        };
        let mut status = ExitCode::SUCCESS;
        for file in &args.files {
            let data = if file.as_os_str() == "-" {
                let mut buf = String::new();
                io::stdin().read_to_string(&mut buf).map(|_| buf)
            } else {
                fs::read_to_string(file)
            };
            match data
                .map_err(Into::into)
                .and_then(|s| Document::evaluate(&s, query.as_ref()))
            {
                Ok(Some(s)) => println!("{s}"),
                Ok(None) => (),
                Err(e) => {
                    eprintln!("xmllint: {}: {e}", file.display());
                    status = ExitCode::from(1);
                }
            }
        }
        status
    })
}
