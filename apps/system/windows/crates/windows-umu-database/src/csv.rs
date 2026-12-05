use crate::error::{Error, Result};

pub(crate) fn rows(text: &str) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut line = 1;
    let mut quote_line = None;
    while let Some(letter) = chars.next() {
        match (letter, quote_line) {
            ('"', Some(_)) if chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            ('"', Some(_)) => quote_line = None,
            ('"', None) if field.is_empty() => quote_line = Some(line),
            ('\n', Some(_)) => {
                line += 1;
                field.push('\n');
            }
            (_, Some(_)) => field.push(letter),
            (',', None) => row.push(std::mem::take(&mut field)),
            ('\r', None) if chars.peek() == Some(&'\n') => {}
            ('\n', None) => {
                line += 1;
                finish(&mut rows, &mut row, &mut field);
            }
            (_, None) => field.push(letter),
        }
    }
    if let Some(line) = quote_line {
        return Err(Error::UnterminatedQuote { line });
    }
    finish(&mut rows, &mut row, &mut field);
    Ok(rows)
}

fn finish(rows: &mut Vec<Vec<String>>, row: &mut Vec<String>, field: &mut String) {
    row.push(std::mem::take(field));
    let blank = row.len() == 1 && row[0].is_empty();
    let finished = std::mem::take(row);
    if !blank {
        rows.push(finished);
    }
}
