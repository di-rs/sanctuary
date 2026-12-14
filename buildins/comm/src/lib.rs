use std::{cmp::Ordering, io::BufRead};

#[derive(Debug, Clone, Copy)]
pub enum Column<'a> {
    Col1(&'a str),
    Col2(&'a str),
    Col3(&'a str),
}

pub trait Reporter {
    /// # Errors
    /// Returns an error when the selected column cannot be written.
    fn report(&self, col: Column) -> std::io::Result<()>;
}

/// # Errors
/// Returns decoding, input I/O, or reporter output errors
pub fn get_lines(
    reader1: impl BufRead,
    reader2: impl BufRead,
    insensitive: bool,
    reporter: &impl Reporter,
) -> std::io::Result<()> {
    compare(reader1, reader2, insensitive, |column| {
        reporter.report(column)
    })
}

/// Visit the selected column for each line from two sorted streams.
///
/// # Errors
/// Returns decoding, input, or visitor output errors.
pub fn compare(
    mut left: impl BufRead,
    mut right: impl BufRead,
    insensitive: bool,
    mut visit: impl FnMut(Column<'_>) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let (mut a, mut b) = (String::new(), String::new());
    let mut has_left = next_line(&mut left, &mut a, insensitive)?;
    let mut has_right = next_line(&mut right, &mut b, insensitive)?;
    loop {
        let order = match (has_left, has_right) {
            (true, true) => a.cmp(&b),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => return Ok(()),
        };
        visit(match order {
            Ordering::Less => Column::Col1(&a),
            Ordering::Greater => Column::Col2(&b),
            Ordering::Equal => Column::Col3(&a),
        })?;
        if !order.is_gt() {
            has_left = next_line(&mut left, &mut a, insensitive)?;
        }
        if !order.is_lt() {
            has_right = next_line(&mut right, &mut b, insensitive)?;
        }
    }
}

fn next_line(
    input: &mut impl BufRead,
    line: &mut String,
    insensitive: bool,
) -> std::io::Result<bool> {
    line.clear();
    if input.read_line(line)? == 0 {
        return Ok(false);
    }
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    if insensitive {
        if line.is_ascii() {
            line.make_ascii_lowercase();
        } else {
            *line = line.to_lowercase();
        }
    }
    Ok(true)
}

cli_schema::export_cli!(comm);
