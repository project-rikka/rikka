use std::fmt::{self, Display, Formatter, Write};

use crate::value::{Object, Value};

fn indent(f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
    for _ in 0..depth {
        f.write_char('\t')?;
    }
    Ok(())
}

fn quote(f: &mut Formatter<'_>, text: &str) -> fmt::Result {
    f.write_char('"')?;
    for next in text.chars() {
        match next {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\t' => f.write_str("\\t")?,
            _ => f.write_char(next)?,
        }
    }
    f.write_char('"')
}

fn object(f: &mut Formatter<'_>, object: &Object, depth: usize) -> fmt::Result {
    for entry in object {
        indent(f, depth)?;
        quote(f, &entry.key)?;
        match &entry.value {
            Value::Text(text) => {
                f.write_str("\t\t")?;
                quote(f, text)?;
                f.write_char('\n')?;
            }
            Value::Object(child) => {
                f.write_char('\n')?;
                indent(f, depth)?;
                f.write_str("{\n")?;
                self::object(f, child, depth + 1)?;
                indent(f, depth)?;
                f.write_str("}\n")?;
            }
        }
    }
    Ok(())
}

impl Display for Object {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        object(f, self, 0)
    }
}
