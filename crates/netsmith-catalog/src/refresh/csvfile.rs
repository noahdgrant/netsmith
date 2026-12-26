//! A catalog file as text, with the byte span of every cell and the line each record starts on,
//! so a message can name the line of a cell.
//!
//! The rules for what a field is are those of `netsmith_core::csv::parse_csv` (a quote starts a
//! quoted field only at its start, `""` is a quote inside one, a blank line is no record).

/// Where one cell is in the text: from its opening quote, if it has one, to just after its
/// closing quote or its last character.
#[derive(Debug, Clone, Copy)]
struct Span {
    start: usize,
    end: usize,
}

/// One line of the file that holds cells (a quoted cell may hold newlines, so a record may
/// cover several lines).
#[derive(Debug, Clone)]
struct Record {
    /// The 1-based line the record starts on, as a message names it.
    line: usize,
    cells: Vec<Span>,
}

#[derive(Debug, Clone)]
pub struct CsvFile {
    text: String,
    records: Vec<Record>,
}

impl CsvFile {
    /// Read `text`. `file` is what messages call it.
    pub fn parse(file: &str, text: String) -> Result<CsvFile, String> {
        let mut records: Vec<Record> = Vec::new();
        let mut cells: Vec<Span> = Vec::new();
        let mut cell_start: Option<usize> = None;
        let mut quoted = false;
        let mut started = false;
        let (mut line, mut record_line, mut quote_line) = (1, 1, 1);
        let mut chars = text.char_indices().peekable();
        let close = |cells: &mut Vec<Span>, start: Option<usize>, at: usize| {
            let start = start.unwrap_or(at);
            // A carriage return before the newline belongs to the line ending.
            let end = if at > start && text.as_bytes()[at - 1] == b'\r' {
                at - 1
            } else {
                at
            };
            cells.push(Span { start, end });
        };
        while let Some((i, c)) = chars.next() {
            if c == '\n' {
                line += 1;
            }
            if quoted {
                match c {
                    '"' if chars.peek().is_some_and(|&(_, n)| n == '"') => {
                        chars.next();
                    }
                    '"' => quoted = false,
                    _ => {}
                }
                continue;
            }
            if !started && !matches!(c, '\n' | '\r') {
                record_line = line;
            }
            match c {
                '"' if cell_start.is_none() => {
                    quoted = true;
                    quote_line = line;
                    started = true;
                    cell_start = Some(i);
                }
                ',' => {
                    close(&mut cells, cell_start.take(), i);
                    started = true;
                }
                '\r' => {}
                '\n' => {
                    if started || cell_start.is_some() {
                        close(&mut cells, cell_start.take(), i);
                        records.push(Record {
                            line: record_line,
                            cells: std::mem::take(&mut cells),
                        });
                    }
                    started = false;
                }
                _ => {
                    cell_start.get_or_insert(i);
                    started = true;
                }
            }
        }
        if quoted {
            return Err(format!(
                "{file}:{quote_line}: a quoted field is never closed"
            ));
        }
        if started || cell_start.is_some() {
            close(&mut cells, cell_start.take(), text.len());
            records.push(Record {
                line: record_line,
                cells,
            });
        }
        Ok(CsvFile { text, records })
    }

    /// The number of records, the header included.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// The text as read, with no edit applied.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// The 1-based line a record starts on.
    pub fn line(&self, record: usize) -> usize {
        self.records[record].line
    }

    /// The number of cells in a record.
    pub fn width(&self, record: usize) -> usize {
        self.records[record].cells.len()
    }

    /// The header's names, trimmed.
    pub fn header(&self) -> Vec<String> {
        (0..self.width(0))
            .map(|c| self.value(0, c).trim().to_string())
            .collect()
    }

    /// A cell as the CSV means it: without its quotes, with `""` read as `"`. The text of a
    /// cell that an edit has changed is not what this gives; call it on the file as read.
    pub fn value(&self, record: usize, cell: usize) -> String {
        let span = self.records[record].cells[cell];
        let raw = &self.text[span.start..span.end];
        match raw.strip_prefix('"') {
            Some(inner) => inner
                .strip_suffix('"')
                .unwrap_or(inner)
                .replace("\"\"", "\""),
            None => raw.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> CsvFile {
        CsvFile::parse("t.csv", text.to_string()).unwrap()
    }

    #[test]
    fn cells_read_as_the_loader_reads_them() {
        let f = parse("a,b,c\r\n1,\"x,y\"\"z\",3\r\n\r\n4,5,6");
        assert_eq!(f.len(), 3);
        assert_eq!(f.header(), ["a", "b", "c"]);
        assert_eq!(f.value(1, 1), "x,y\"z");
        assert_eq!(f.value(1, 2), "3");
        assert_eq!((f.line(1), f.line(2)), (2, 4));
        assert_eq!(f.value(2, 2), "6");
    }

    #[test]
    fn an_unclosed_quote_is_refused_with_its_line() {
        let e = CsvFile::parse("t.csv", "a\n\"b\n".to_string()).unwrap_err();
        assert_eq!(e, "t.csv:2: a quoted field is never closed");
    }
}
