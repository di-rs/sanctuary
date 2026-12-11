mod filter;
mod number;
mod value;

pub use filter::Filter;
pub use value::Json;

use std::io::{self, Write};

#[derive(Clone, Copy)]
pub struct Render {
    pub raw_strings: bool,
    pub compact: bool,
    pub sort_keys: bool,
}

impl Render {
    /// # Errors
    /// Returns serialization or output errors raised while writing a result.
    pub fn line(self, mut value: Json, mut output: impl Write) -> io::Result<()> {
        if self.sort_keys {
            value.sort();
        }
        match &value {
            Json::String(s) if self.raw_strings => output.write_all(s.as_bytes())?,
            _ if self.compact => serde_json::to_writer(&mut output, &value)?,
            _ => serde_json::to_writer_pretty(&mut output, &value)?,
        }
        output.write_all(b"\n")
    }
}
