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

pub struct QueryOutput<W> {
    writer: W,
    render: Render,
    last: Option<bool>,
    failed: bool,
}

impl<W: Write> QueryOutput<W> {
    pub const fn new(writer: W, render: Render) -> Self {
        Self {
            writer,
            render,
            last: None,
            failed: false,
        }
    }

    /// Write results for one input. A returned diagnostic ends that input's filter.
    ///
    /// # Errors
    /// Returns serialization and output errors.
    pub fn emit(&mut self, filter: &Filter, input: Json) -> io::Result<Option<String>> {
        self.failed = false;
        let mut last = None;
        for result in filter.results(input) {
            match result {
                Ok(value) => {
                    last = Some(value.truth());
                    self.render.line(value, &mut self.writer)?;
                }
                Err(error) => {
                    self.failed = true;
                    self.writer.flush()?;
                    return Ok(Some(error));
                }
            }
        }
        // jq's exit-status flag uses the last output of a completed input.
        self.last = last.or(self.last);
        Ok(None)
    }

    /// # Errors
    /// Returns any error flushing the output.
    pub fn finish(&mut self, exit_status: bool) -> io::Result<u8> {
        self.writer.flush()?;
        Ok(if self.failed {
            5
        } else if exit_status {
            self.last.map_or(4, |truth| u8::from(!truth))
        } else {
            0
        })
    }
}
