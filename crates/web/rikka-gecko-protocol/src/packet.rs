use std::collections::VecDeque;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

pub const MAX_PACKET: usize = 64 * 1024;

pub const MAX_FDS: usize = 8;

const HEADER: usize = 4;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PacketError {
    #[error("packet of {length} bytes exceeds the {MAX_PACKET} byte limit")]
    TooLarge { length: usize },
    #[error("packet carries {count} file descriptors, more than {MAX_FDS}")]
    TooManyFds { count: usize },
    #[error("packet is shorter than its header")]
    Short,
    #[error("unknown opcode {0}")]
    Opcode(u16),
    #[error("packet ended inside a field")]
    Truncated,
    #[error("packet has {0} bytes after its last field")]
    Trailing(usize),
    #[error("header announces {announced} file descriptors but {received} arrived")]
    FdCount { announced: usize, received: usize },
    #[error("packet left {0} file descriptors unused")]
    UnusedFds(usize),
    #[error("packet needs a file descriptor it did not carry")]
    MissingFd,
    #[error("string is not UTF-8")]
    Utf8,
    #[error("invalid value {value} for {field}")]
    Invalid { field: &'static str, value: u64 },
}

#[derive(Debug)]
pub struct Packet<'a> {
    bytes: Vec<u8>,
    fds: Vec<BorrowedFd<'a>>,
}

impl<'a> Packet<'a> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn fds(&self) -> &[BorrowedFd<'a>] {
        &self.fds
    }
}

#[derive(Debug)]
pub struct Writer<'a> {
    bytes: Vec<u8>,
    fds: Vec<BorrowedFd<'a>>,
}

impl<'a> Writer<'a> {
    pub fn new(opcode: u16) -> Writer<'a> {
        let mut bytes = Vec::with_capacity(64);
        bytes.extend_from_slice(&opcode.to_le_bytes());
        bytes.extend_from_slice(&[0, 0]);
        Writer {
            bytes,
            fds: Vec::new(),
        }
    }

    pub fn put<T: Field>(&mut self, value: &'a T) -> &mut Writer<'a> {
        value.write(self);
        self
    }

    pub fn put_u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub fn put_u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn put_u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn put_u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn put_i32(&mut self, value: i32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn put_f32(&mut self, value: f32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn put_f64(&mut self, value: f64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub fn put_str(&mut self, value: &str) {
        self.put_u32(value.len() as u32);
        self.bytes.extend_from_slice(value.as_bytes());
    }

    pub fn put_fd(&mut self, fd: BorrowedFd<'a>) {
        self.fds.push(fd);
    }

    pub fn finish(mut self) -> Result<Packet<'a>, PacketError> {
        if self.bytes.len() > MAX_PACKET {
            return Err(PacketError::TooLarge {
                length: self.bytes.len(),
            });
        }
        if self.fds.len() > MAX_FDS {
            return Err(PacketError::TooManyFds {
                count: self.fds.len(),
            });
        }
        self.bytes[2..HEADER].copy_from_slice(&(self.fds.len() as u16).to_le_bytes());
        Ok(Packet {
            bytes: self.bytes,
            fds: self.fds,
        })
    }
}

#[derive(Debug)]
pub struct Reader<'a> {
    bytes: &'a [u8],
    fds: VecDeque<OwnedFd>,
}

impl<'a> Reader<'a> {
    pub fn open(bytes: &'a [u8], fds: Vec<OwnedFd>) -> Result<(u16, Reader<'a>), PacketError> {
        let Some((header, body)) = bytes.split_first_chunk::<HEADER>() else {
            return Err(PacketError::Short);
        };
        let opcode = u16::from_le_bytes([header[0], header[1]]);
        let announced = usize::from(u16::from_le_bytes([header[2], header[3]]));
        if announced != fds.len() {
            return Err(PacketError::FdCount {
                announced,
                received: fds.len(),
            });
        }
        Ok((
            opcode,
            Reader {
                bytes: body,
                fds: fds.into(),
            },
        ))
    }

    pub fn get<T: Field>(&mut self) -> Result<T, PacketError> {
        T::read(self)
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], PacketError> {
        let Some((head, rest)) = self.bytes.split_first_chunk::<N>() else {
            return Err(PacketError::Truncated);
        };
        self.bytes = rest;
        Ok(*head)
    }

    pub fn get_u8(&mut self) -> Result<u8, PacketError> {
        Ok(self.take::<1>()?[0])
    }

    pub fn get_u16(&mut self) -> Result<u16, PacketError> {
        Ok(u16::from_le_bytes(self.take()?))
    }

    pub fn get_u32(&mut self) -> Result<u32, PacketError> {
        Ok(u32::from_le_bytes(self.take()?))
    }

    pub fn get_u64(&mut self) -> Result<u64, PacketError> {
        Ok(u64::from_le_bytes(self.take()?))
    }

    pub fn get_i32(&mut self) -> Result<i32, PacketError> {
        Ok(i32::from_le_bytes(self.take()?))
    }

    pub fn get_f32(&mut self) -> Result<f32, PacketError> {
        Ok(f32::from_le_bytes(self.take()?))
    }

    pub fn get_f64(&mut self) -> Result<f64, PacketError> {
        Ok(f64::from_le_bytes(self.take()?))
    }

    pub fn get_str(&mut self) -> Result<String, PacketError> {
        let length = self.get_u32()? as usize;
        if length > self.bytes.len() {
            return Err(PacketError::Truncated);
        }
        let (text, rest) = self.bytes.split_at(length);
        self.bytes = rest;
        String::from_utf8(text.to_vec()).map_err(|_| PacketError::Utf8)
    }

    pub fn get_fd(&mut self) -> Result<OwnedFd, PacketError> {
        self.fds.pop_front().ok_or(PacketError::MissingFd)
    }

    pub fn finish(self) -> Result<(), PacketError> {
        if !self.bytes.is_empty() {
            return Err(PacketError::Trailing(self.bytes.len()));
        }
        if !self.fds.is_empty() {
            return Err(PacketError::UnusedFds(self.fds.len()));
        }
        Ok(())
    }
}

pub trait Field: Sized {
    fn write<'a>(&'a self, writer: &mut Writer<'a>);
    fn read(reader: &mut Reader<'_>) -> Result<Self, PacketError>;
}

macro_rules! scalar_field {
    ($($ty:ty => $put:ident, $get:ident;)*) => {
        $(
            impl Field for $ty {
                fn write<'a>(&'a self, writer: &mut Writer<'a>) {
                    writer.$put(*self);
                }

                fn read(reader: &mut Reader<'_>) -> Result<Self, PacketError> {
                    reader.$get()
                }
            }
        )*
    };
}

scalar_field! {
    u8 => put_u8, get_u8;
    u16 => put_u16, get_u16;
    u32 => put_u32, get_u32;
    u64 => put_u64, get_u64;
    i32 => put_i32, get_i32;
    f32 => put_f32, get_f32;
    f64 => put_f64, get_f64;
}

impl Field for bool {
    fn write<'a>(&'a self, writer: &mut Writer<'a>) {
        writer.put_u8(u8::from(*self));
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, PacketError> {
        match reader.get_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            value => Err(PacketError::Invalid {
                field: "bool",
                value: u64::from(value),
            }),
        }
    }
}

impl Field for String {
    fn write<'a>(&'a self, writer: &mut Writer<'a>) {
        writer.put_str(self);
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, PacketError> {
        reader.get_str()
    }
}

impl Field for OwnedFd {
    fn write<'a>(&'a self, writer: &mut Writer<'a>) {
        writer.put_fd(self.as_fd());
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, PacketError> {
        reader.get_fd()
    }
}

impl<T: Field> Field for Vec<T> {
    fn write<'a>(&'a self, writer: &mut Writer<'a>) {
        writer.put_u32(self.len() as u32);
        for item in self {
            item.write(writer);
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, PacketError> {
        let count = reader.get_u32()? as usize;
        if count > reader.bytes.len() + reader.fds.len() {
            return Err(PacketError::Truncated);
        }
        (0..count).map(|_| T::read(reader)).collect()
    }
}

impl<T: Field> Field for Option<T> {
    fn write<'a>(&'a self, writer: &mut Writer<'a>) {
        match self {
            Some(value) => {
                writer.put_u8(1);
                value.write(writer);
            }
            None => writer.put_u8(0),
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, PacketError> {
        match reader.get_u8()? {
            0 => Ok(None),
            1 => T::read(reader).map(Some),
            value => Err(PacketError::Invalid {
                field: "option",
                value: u64::from(value),
            }),
        }
    }
}

macro_rules! wire_struct {
    ($(#[$meta:meta])* pub struct $name:ident { $(pub $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$meta])*
        pub struct $name {
            $(pub $field: $ty),*
        }

        impl $crate::packet::Field for $name {
            fn write<'a>(&'a self, writer: &mut $crate::packet::Writer<'a>) {
                $(writer.put(&self.$field);)*
            }

            fn read(
                reader: &mut $crate::packet::Reader<'_>,
            ) -> Result<Self, $crate::packet::PacketError> {
                Ok(Self { $($field: reader.get()?),* })
            }
        }
    };
}

macro_rules! wire_enum {
    ($(#[$meta:meta])* pub enum $name:ident { $($variant:ident = $value:literal),* $(,)? }) => {
        $(#[$meta])*
        #[repr(u8)]
        pub enum $name {
            $($variant = $value),*
        }

        impl $crate::packet::Field for $name {
            fn write<'a>(&'a self, writer: &mut $crate::packet::Writer<'a>) {
                writer.put_u8(*self as u8);
            }

            fn read(
                reader: &mut $crate::packet::Reader<'_>,
            ) -> Result<Self, $crate::packet::PacketError> {
                match reader.get_u8()? {
                    $($value => Ok(Self::$variant),)*
                    value => Err($crate::packet::PacketError::Invalid {
                        field: stringify!($name),
                        value: u64::from(value),
                    }),
                }
            }
        }
    };
}

macro_rules! wire_messages {
    ($(#[$meta:meta])* pub enum $name:ident {
        $($variant:ident = $opcode:literal { $($field:ident : $ty:ty),* $(,)? }),* $(,)?
    }) => {
        $(#[$meta])*
        pub enum $name {
            $($variant { $($field: $ty),* }),*
        }

        impl $crate::packet::Message for $name {
            fn encode(&self) -> Result<$crate::packet::Packet<'_>, $crate::packet::PacketError> {
                match self {
                    $(
                        Self::$variant { $($field),* } => {
                            let mut writer = $crate::packet::Writer::new($opcode);
                            $(writer.put($field);)*
                            writer.finish()
                        }
                    )*
                }
            }

            fn decode(
                bytes: &[u8],
                fds: Vec<std::os::fd::OwnedFd>,
            ) -> Result<Self, $crate::packet::PacketError> {
                let (opcode, mut reader) = $crate::packet::Reader::open(bytes, fds)?;
                let message = match opcode {
                    $($opcode => Self::$variant { $($field: reader.get()?),* },)*
                    other => return Err($crate::packet::PacketError::Opcode(other)),
                };
                reader.finish()?;
                Ok(message)
            }
        }
    };
}

macro_rules! wire_flags {
    ($(#[$meta:meta])* pub struct $name:ident: $bits:ty {
        $(const $flag:ident = $value:expr;)*
    }) => {
        bitflags::bitflags! {
            $(#[$meta])*
            pub struct $name: $bits {
                $(const $flag = $value;)*
            }
        }

        impl $crate::packet::Field for $name {
            fn write<'a>(&'a self, writer: &mut $crate::packet::Writer<'a>) {
                $crate::packet::Bits::put(self.bits(), writer);
            }

            fn read(
                reader: &mut $crate::packet::Reader<'_>,
            ) -> Result<Self, $crate::packet::PacketError> {
                let bits: $bits = reader.get()?;
                Self::from_bits(bits).ok_or($crate::packet::PacketError::Invalid {
                    field: stringify!($name),
                    value: u64::from(bits),
                })
            }
        }
    };
}

pub trait Bits {
    fn put(self, writer: &mut Writer<'_>);
}

impl Bits for u8 {
    fn put(self, writer: &mut Writer<'_>) {
        writer.put_u8(self);
    }
}

impl Bits for u32 {
    fn put(self, writer: &mut Writer<'_>) {
        writer.put_u32(self);
    }
}

pub trait Message: Sized {
    fn encode(&self) -> Result<Packet<'_>, PacketError>;
    fn decode(bytes: &[u8], fds: Vec<OwnedFd>) -> Result<Self, PacketError>;
}

pub(crate) use {wire_enum, wire_flags, wire_messages, wire_struct};
