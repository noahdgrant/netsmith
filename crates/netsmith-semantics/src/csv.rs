//! An RFC 4180 reader: quoted cells hold commas (a curve, a source).
//!
//! - Cells are separated by `,` and records by a newline (`\n` or `\r\n`).
//! - A cell that begins with `"` is quoted: it holds commas and newlines, and `""` in it is
//!   one `"`. Text after its closing quote, before the next `,`, is kept as written.
//! - A blank line is no record, and a byte-order mark at the start is skipped.

use netsmith_syntax::Span;

/// A line of a CSV file: its cells, and the 1-based line it starts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    pub line: usize,
    pub cells: Vec<String>,
    /// The bytes of each cell in the file, its quotes included.
    pub spans: Vec<Span>,
}

impl Record {
    /// The span of the whole record.
    pub fn span(&self) -> Span {
        match (self.spans.first(), self.spans.last()) {
            (Some(a), Some(b)) => a.to(*b),
            _ => Span::default(),
        }
    }
}

/// The records of `text`, the header first; the error names the line of a quote left open.
pub(crate) fn records(text: &str) -> Result<Vec<Record>, (usize, String)> {
    let bytes = text.as_bytes();
    let mut pos = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let mut line = 1;
    let mut out = Vec::new();
    while pos < bytes.len() {
        let start_line = line;
        let mut cells = Vec::new();
        let mut spans = Vec::new();
        loop {
            let start = pos;
            let mut cell = String::new();
            if bytes.get(pos) == Some(&b'"') {
                let open_line = line;
                pos += 1;
                loop {
                    match bytes.get(pos) {
                        None => {
                            return Err((
                                open_line,
                                format!("line {open_line}: a quote opens here and does not close"),
                            ));
                        }
                        Some(b'"') if bytes.get(pos + 1) == Some(&b'"') => {
                            cell.push('"');
                            pos += 2;
                        }
                        Some(b'"') => {
                            pos += 1;
                            break;
                        }
                        Some(_) => {
                            let c = text[pos..].chars().next().unwrap_or('\0');
                            if c == '\n' {
                                line += 1;
                            }
                            cell.push(c);
                            pos += c.len_utf8();
                        }
                    }
                }
            }
            let rest = pos;
            while pos < bytes.len() && !matches!(bytes[pos], b',' | b'\n') {
                pos += 1;
            }
            cell.push_str(text[rest..pos].trim_end_matches('\r'));
            let end = if text[rest..pos].ends_with('\r') {
                pos - 1
            } else {
                pos
            };
            cells.push(cell);
            spans.push(Span::new(start, end));
            match bytes.get(pos) {
                Some(b',') => pos += 1,
                Some(b'\n') => {
                    pos += 1;
                    line += 1;
                    break;
                }
                _ => break,
            }
        }
        let blank = cells.len() == 1 && cells[0].is_empty();
        if !blank {
            out.push(Record {
                line: start_line,
                cells,
                spans,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str) -> Vec<Vec<String>> {
        records(text)
            .expect("it reads")
            .into_iter()
            .map(|r| r.cells)
            .collect()
    }

    #[test]
    fn quoted_cells_hold_commas_quotes_and_newlines() {
        let text =
            "a,b,c\r\n1,\"linear { 0V: 1, 6.3V: 0.5 }\",\"say \"\"hi\"\"\"\n\n2,\"two\nlines\",\n";
        assert_eq!(
            cells(text),
            vec![
                vec!["a", "b", "c"],
                vec!["1", "linear { 0V: 1, 6.3V: 0.5 }", "say \"hi\""],
                vec!["2", "two\nlines", ""],
            ]
        );
        let lines: Vec<usize> = records(text).unwrap().iter().map(|r| r.line).collect();
        assert_eq!(lines, vec![1, 2, 4]);
    }

    #[test]
    fn spans_cover_each_cell() {
        let text = "ab,\"c,d\"\nx";
        let r = records(text).unwrap();
        assert_eq!(r[0].spans[0].text(text), "ab");
        assert_eq!(r[0].spans[1].text(text), "\"c,d\"");
        assert_eq!(r[1].spans[0].text(text), "x");
    }

    #[test]
    fn a_quote_left_open_names_its_line() {
        assert_eq!(
            records("a,b\n1,\"open\n2,3\n"),
            Err((
                2,
                "line 2: a quote opens here and does not close".to_string()
            ))
        );
    }
}
