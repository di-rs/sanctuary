use chrono::{
    DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc,
    format::{Item, StrftimeItems},
};
use clap::Parser;
use cli_schema::Schema;
use std::{
    fmt::Display,
    fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long = "utc",
        alias = "universal",
        help = "Use UTC for input and output"
    )]
    utc: bool,
    #[arg(
        short = 'd',
        long = "date",
        conflicts_with = "reference",
        value_name = "TIME",
        help = "Use a Unix timestamp or ISO date and time"
    )]
    time: Option<String>,
    #[arg(
        short,
        long,
        value_name = "FILE",
        help = "Use the file modification time"
    )]
    reference: Option<PathBuf>,
    #[arg(
        short = 'R',
        long = "rfc-email",
        conflicts_with = "format",
        help = "Use RFC email date format"
    )]
    email: bool,
    #[arg(short='I', long="iso-8601", value_name="PRECISION", num_args=0..=1, require_equals=true, default_missing_value="date", value_parser=["date","hours","minutes","seconds","ns"], conflicts_with_all=["email","format"], help="Use ISO 8601 format")]
    iso: Option<String>,
    #[arg(
        value_name = "+FORMAT",
        help = "Format the date using strftime conversions"
    )]
    format: Option<String>,
}

fn epoch(text: &str) -> Option<DateTime<Utc>> {
    let negative = text.starts_with('-');
    let signed = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, fraction) = signed.split_once('.').unwrap_or((signed, ""));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > 9
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let seconds = whole.parse::<i128>().ok()?;
    let scale = 9_u32.checked_sub(u32::try_from(fraction.len()).ok()?)?;
    let sub = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse::<i128>()
            .ok()?
            .checked_mul(10_i128.checked_pow(scale)?)?
    };
    let total = seconds.checked_mul(1_000_000_000)?.checked_add(sub)?;
    let total = if negative {
        total.checked_neg()?
    } else {
        total
    };
    DateTime::from_timestamp(
        i64::try_from(total.div_euclid(1_000_000_000)).ok()?,
        u32::try_from(total.rem_euclid(1_000_000_000)).ok()?,
    )
}

fn parse_time(text: &str, utc: bool) -> Option<DateTime<Utc>> {
    if let Some(value) = text.strip_prefix('@') {
        return epoch(value);
    }
    if let Ok(value) = DateTime::parse_from_rfc3339(text) {
        return Some(value.to_utc());
    }
    let value = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f")
        .ok()
        .or_else(|| {
            NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .ok()?
                .and_hms_opt(0, 0, 0)
        })?;
    if utc {
        Some(value.and_utc())
    } else {
        Local
            .from_local_datetime(&value)
            .single()
            .map(|d| d.to_utc())
    }
}

fn format_date<T: TimeZone>(time: &DateTime<T>, format: &str, utc: bool) -> io::Result<String>
where
    T::Offset: Display,
{
    let mut normalized = String::with_capacity(format.len());
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            normalized.push(c);
            continue;
        }
        match chars.next() {
            Some('N') => normalized.push_str("%f"),
            Some('Z') if utc => normalized.push_str("UTC"),
            Some(next) => {
                normalized.push('%');
                normalized.push(next);
            }
            None => return Err(io::Error::other("incomplete time format")),
        }
    }
    let items = StrftimeItems::new(&normalized);
    if items.clone().any(|i| i == Item::Error) {
        return Err(io::Error::other("unsupported time format"));
    }
    Ok(time.format_with_items(items).to_string())
}

fn local_zone_is_utc() -> bool {
    let name = std::env::var("TZ")
        .ok()
        .or_else(|| iana_time_zone::get_timezone().ok());
    name.is_some_and(|name| {
        let zone = name.strip_prefix(':').unwrap_or(&name);
        let zone = zone
            .rsplit_once("/zoneinfo/")
            .map_or(zone, |(_, relative)| relative);
        matches!(
            zone.strip_prefix("Etc/").unwrap_or(zone),
            "UTC" | "UTC0" | "UCT" | "Universal" | "Zulu"
        )
    })
}

fn run(args: &Args) -> io::Result<()> {
    let time = if let Some(path) = &args.reference {
        DateTime::<Utc>::from(fs::metadata(path)?.modified()?)
    } else if let Some(text) = &args.time {
        parse_time(text, args.utc)
            .ok_or_else(|| io::Error::other(format!("invalid date: {text}")))?
    } else {
        Utc::now()
    };
    let template = if args.email {
        "%a, %d %b %Y %H:%M:%S %z"
    } else if let Some(precision) = args.iso.as_deref() {
        match precision {
            "ns" => "%Y-%m-%dT%H:%M:%S,%N%:z",
            "seconds" => "%Y-%m-%dT%H:%M:%S%:z",
            "minutes" => "%Y-%m-%dT%H:%M%:z",
            "hours" => "%Y-%m-%dT%H%:z",
            _ => "%F",
        }
    } else if let Some(value) = &args.format {
        value
            .strip_prefix('+')
            .ok_or_else(|| io::Error::other("expected +FORMAT"))?
    } else {
        "%a %b %e %H:%M:%S %Z %Y"
    };
    let output = if args.utc {
        format_date(&time, template, true)?
    } else {
        let local = time.with_timezone(&Local);
        format_date(&local, template, local_zone_is_utc())?
    };
    writeln!(io::stdout().lock(), "{output}")
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("date: {error}");
            ExitCode::FAILURE
        }
    })
}
