use std::io::{self, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::ser::Formatter;

const INDENT: &[u8] = b"  ";

pub(crate) fn encode<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, serde_json::Error> {
    let mut bytes = Vec::new();
    value.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes,
        Canonical::default(),
    ))?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Why the bytes of a document are refused.
#[derive(Debug, thiserror::Error)]
pub enum JsonError {
    #[error(transparent)]
    Syntax(#[from] serde_json::Error),
    #[error("line {line} is not in canonical form")]
    NotCanonical { line: usize },
}

pub(crate) fn decode<T: DeserializeOwned + Serialize>(bytes: &[u8]) -> Result<T, JsonError> {
    let value: T = serde_json::from_slice(bytes)?;
    require_canonical(bytes, &encode(&value)?)?;
    Ok(value)
}

pub(crate) fn require_canonical(bytes: &[u8], expected: &[u8]) -> Result<(), JsonError> {
    if bytes == expected {
        return Ok(());
    }
    let common = bytes
        .iter()
        .zip(expected)
        .take_while(|(one, other)| one == other)
        .count();
    let line = 1 + bytes[..common]
        .iter()
        .filter(|&&byte| byte == b'\n')
        .count();
    Err(JsonError::NotCanonical { line })
}

#[derive(Default)]
struct Canonical {
    arrays: Vec<ArrayLayout>,
    depth: usize,
    waiting: Option<Waiting>,
    has_value: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArrayLayout {
    Unknown,
    Line,
    Block,
    Object,
}

#[derive(Clone, Copy)]
struct Waiting {
    first: bool,
}

impl Canonical {
    fn line<W: ?Sized + Write>(&self, writer: &mut W) -> io::Result<()> {
        writer.write_all(b"\n")?;
        (0..self.depth).try_for_each(|_| writer.write_all(INDENT))
    }

    fn value<W: ?Sized + Write>(&mut self, writer: &mut W, is_number: bool) -> io::Result<()> {
        let Some(Waiting { first }) = self.waiting.take() else {
            return Ok(());
        };
        if let Some(layout) = self.arrays.last_mut()
            && *layout == ArrayLayout::Unknown
        {
            *layout = match is_number {
                true => ArrayLayout::Line,
                false => ArrayLayout::Block,
            };
        }
        let inline = self.arrays.last() == Some(&ArrayLayout::Line);
        if inline != is_number {
            return Err(refused("an array mixes numbers with other values"));
        }
        if !first {
            writer.write_all(match inline {
                true => b", ",
                false => b",",
            })?;
        }
        match inline {
            true => Ok(()),
            false => self.line(writer),
        }
    }

    fn number<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        text: impl std::fmt::Display,
    ) -> io::Result<()> {
        self.value(writer, true)?;
        write!(writer, "{text}")
    }
}

fn refused(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

macro_rules! integers {
    ($($method:ident: $kind:ty),*) => {$(
        fn $method<W: ?Sized + Write>(&mut self, writer: &mut W, value: $kind) -> io::Result<()> {
            self.number(writer, value)
        }
    )*};
}

impl Formatter for Canonical {
    integers! {
        write_i8: i8, write_i16: i16, write_i32: i32, write_i64: i64, write_i128: i128,
        write_u8: u8, write_u16: u16, write_u32: u32, write_u64: u64, write_u128: u128
    }

    fn write_null<W: ?Sized + Write>(&mut self, _: &mut W) -> io::Result<()> {
        Err(refused("a number is not finite"))
    }

    fn write_bool<W: ?Sized + Write>(&mut self, writer: &mut W, value: bool) -> io::Result<()> {
        self.value(writer, false)?;
        write!(writer, "{value}")
    }

    fn write_f32<W: ?Sized + Write>(&mut self, writer: &mut W, value: f32) -> io::Result<()> {
        self.value(writer, true)?;
        let value = if value == 0.0 { 0.0 } else { value };
        serde_json::ser::CompactFormatter.write_f32(writer, value)
    }

    fn write_f64<W: ?Sized + Write>(&mut self, _: &mut W, _: f64) -> io::Result<()> {
        Err(refused("numbers are kept in single precision"))
    }

    fn begin_string<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.value(writer, false)?;
        writer.write_all(b"\"")
    }

    fn begin_array<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.value(writer, false)?;
        self.arrays.push(ArrayLayout::Unknown);
        self.depth += 1;
        self.has_value = false;
        writer.write_all(b"[")
    }

    fn end_array<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.depth -= 1;
        if self.arrays.pop() == Some(ArrayLayout::Block) {
            self.line(writer)?;
        }
        self.has_value = true;
        writer.write_all(b"]")
    }

    fn begin_array_value<W: ?Sized + Write>(&mut self, _: &mut W, first: bool) -> io::Result<()> {
        self.waiting = Some(Waiting { first });
        Ok(())
    }

    fn begin_object<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.value(writer, false)?;
        self.arrays.push(ArrayLayout::Object);
        self.depth += 1;
        self.has_value = false;
        writer.write_all(b"{")
    }

    fn end_object<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.depth -= 1;
        self.arrays.pop();
        if self.has_value {
            self.line(writer)?;
        }
        self.has_value = true;
        writer.write_all(b"}")
    }

    fn begin_object_key<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        if !first {
            writer.write_all(b",")?;
        }
        self.line(writer)
    }

    fn begin_object_value<W: ?Sized + Write>(&mut self, writer: &mut W) -> io::Result<()> {
        writer.write_all(b": ")
    }

    fn end_object_value<W: ?Sized + Write>(&mut self, _: &mut W) -> io::Result<()> {
        self.has_value = true;
        Ok(())
    }
}
