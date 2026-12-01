//! A small CSV reader for the data safety file.

/// Why a CSV could not be split into rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvProblem {
    /// A quote opened on `line` (1-based) and never closed.
    OpenQuote { line: usize },
}

/// Rows of a CSV: quoted fields may hold commas, doubled quotes and line breaks. A line with
/// nothing on it is no row.
pub fn csv_rows(text: &str) -> std::result::Result<Vec<Vec<String>>, CsvProblem> {
    let mut reader = Reader::default();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if reader.quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    reader.field.push('"');
                }
                '"' => reader.quoted = false,
                _ => {
                    if c == '\n' {
                        reader.line = reader.line.saturating_add(1);
                    }
                    reader.field.push(c);
                }
            }
            continue;
        }
        match c {
            '"' if !reader.in_field => {
                reader.quoted = true;
                reader.in_field = true;
                reader.opened_at = reader.line;
            }
            ',' => reader.end_field(),
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                reader.end_row();
                reader.line = reader.line.saturating_add(1);
            }
            _ => {
                reader.field.push(c);
                reader.in_field = true;
            }
        }
    }
    if reader.quoted {
        return Err(CsvProblem::OpenQuote {
            line: reader.opened_at,
        });
    }
    reader.end_row();
    Ok(reader.rows)
}

struct Reader {
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    field: String,
    /// A field has begun: a character or an opening quote was read.
    in_field: bool,
    quoted: bool,
    opened_at: usize,
    line: usize,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            row: Vec::new(),
            field: String::new(),
            in_field: false,
            quoted: false,
            opened_at: 1,
            line: 1,
        }
    }
}

impl Reader {
    fn end_field(&mut self) {
        self.row.push(std::mem::take(&mut self.field));
        self.in_field = false;
    }

    /// Closes the row; a line with nothing on it is no row.
    fn end_row(&mut self) {
        if self.row.is_empty() && !self.in_field {
            return;
        }
        self.end_field();
        self.rows.push(std::mem::take(&mut self.row));
    }
}

#[cfg(test)]
#[path = "csv_test.rs"]
mod tests;
