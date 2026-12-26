//! The CSV that catalog, offers, curve and supply files are written in: a reader of records,
//! each with the line it starts on.

/// The fields of one CSV record and the 1-based line it starts on.
pub type Record = (usize, Vec<String>);

/// Split CSV text into records of fields, each with the 1-based line it starts on. A field
/// may be quoted, and a quoted field may hold commas, newlines and doubled quotes (`""` is
/// one `"`).
pub fn parse_csv(text: &str) -> Result<Vec<Record>, String> {
    records(text).map_err(|(line, why)| format!("line {line}: {why}"))
}

/// [`parse_csv`], with the line of a problem apart from what it is.
pub fn records(text: &str) -> Result<Vec<Record>, (usize, String)> {
    let mut records: Vec<Record> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    // Whether the current record has any content, so a blank line is not a record.
    let mut started = false;
    let (mut line, mut record_line, mut quote_line) = (1, 1, 1);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        }
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        if !started && !matches!(c, '\n' | '\r') {
            record_line = line;
        }
        match c {
            '"' if field.is_empty() => {
                quoted = true;
                quote_line = line;
                started = true;
            }
            ',' => {
                record.push(std::mem::take(&mut field));
                started = true;
            }
            '\r' => {}
            '\n' => {
                if started || !field.is_empty() {
                    record.push(std::mem::take(&mut field));
                    records.push((record_line, std::mem::take(&mut record)));
                }
                started = false;
            }
            _ => {
                field.push(c);
                started = true;
            }
        }
    }
    if quoted {
        return Err((quote_line, "a quoted field is never closed".to_string()));
    }
    if started || !field.is_empty() {
        record.push(field);
        records.push((record_line, record));
    }
    Ok(records)
}

/// `2026-10-31`.
pub fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    matches!(parts[..], [y, m, d]
        if y.len() == 4 && m.len() == 2 && d.len() == 2
            && [y, m, d].iter().all(|p| p.chars().all(|c| c.is_ascii_digit())))
}
