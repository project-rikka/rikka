use crate::bytes::{Reader, Writer};
use crate::error::DecodeError;
use crate::types::Button;

const KEY: u8 = 0x01;
const BUTTON: u8 = 0x02;
const WHEEL: u8 = 0x03;
const SCROLL: u8 = 0x04;
const RELEASE_ALL: u8 = 0x05;

const NOWHERE: u8 = 0;
const AT: u8 = 1;
const TRAVELLED: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    pub x: u16,
    pub y: u16,
}

/// How far the pointer moved since the session began, in 1/256 of a desktop logical pixel.
///
/// The totals wrap, so only the difference between two of them means anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Travel {
    pub x: i32,
    pub y: i32,
}

impl Travel {
    pub const UNITS_PER_PIXEL: f64 = 256.0;

    /// The way from `earlier` to `self`, in desktop logical pixels.
    #[must_use]
    pub fn since(self, earlier: Travel) -> (f64, f64) {
        let pixels =
            |now: i32, then: i32| f64::from(now.wrapping_sub(then)) / Self::UNITS_PER_PIXEL;
        (pixels(self.x, earlier.x), pixels(self.y, earlier.y))
    }
}

/// Where the viewer's pointer is: a place on the display, or a distance while it is locked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pointing {
    At(Position),
    Travelled(Travel),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputEvent {
    Key { code: u16, pressed: bool },
    Button { button: Button, pressed: bool },
    Wheel { dx: i32, dy: i32 },
    Scroll { dx: f32, dy: f32 },
    ReleaseAll,
}

/// An event together with where the pointer was when it happened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedEvent {
    pub pointer: Option<Pointing>,
    pub event: InputEvent,
}

/// The viewer's input: the newest pointer and every event the desktop has not acknowledged.
///
/// Each datagram repeats what an earlier one may have failed to deliver, so a loss costs no
/// round trip.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub seq: u32,
    pub pointer: Option<Pointing>,
    pub first: u32,
    pub events: Vec<PlacedEvent>,
}

/// What the desktop applied: the newest [`Input`] it saw and the number of the next event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputAck {
    pub input: u32,
    pub next_event: u32,
}

impl Input {
    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        writer.u32(self.seq);
        write_pointer(self.pointer, writer);
        let listed = &self.events[..self.events.len().min(usize::from(u8::MAX))];
        writer.u32(self.first).u8(listed.len() as u8);
        for placed in listed {
            write_pointer(placed.pointer, writer);
            placed.event.write(writer);
        }
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Input, DecodeError> {
        let seq = reader.u32()?;
        let pointer = read_pointer(reader)?;
        let first = reader.u32()?;
        let count = reader.u8()?;
        let events = (0..count)
            .map(|_| {
                Ok(PlacedEvent {
                    pointer: read_pointer(reader)?,
                    event: InputEvent::read(reader)?,
                })
            })
            .collect::<Result<Vec<_>, DecodeError>>()?;
        Ok(Input {
            seq,
            pointer,
            first,
            events,
        })
    }
}

fn write_pointer(pointer: Option<Pointing>, writer: &mut Writer<'_>) {
    match pointer {
        None => writer.u8(NOWHERE),
        Some(Pointing::At(at)) => writer.u8(AT).u16(at.x).u16(at.y),
        Some(Pointing::Travelled(travel)) => writer.u8(TRAVELLED).i32(travel.x).i32(travel.y),
    };
}

fn read_pointer(reader: &mut Reader<'_>) -> Result<Option<Pointing>, DecodeError> {
    match reader.u8()? {
        NOWHERE => Ok(None),
        AT => Ok(Some(Pointing::At(Position {
            x: reader.u16()?,
            y: reader.u16()?,
        }))),
        TRAVELLED => Ok(Some(Pointing::Travelled(Travel {
            x: reader.i32()?,
            y: reader.i32()?,
        }))),
        other => Err(DecodeError::InvalidValue {
            field: "pointer",
            value: u64::from(other),
        }),
    }
}

impl InputEvent {
    fn write(self, writer: &mut Writer<'_>) {
        match self {
            InputEvent::Key { code, pressed } => writer.u8(KEY).u16(code).bool(pressed),
            InputEvent::Button { button, pressed } => {
                writer.u8(BUTTON).u8(button.to_wire()).bool(pressed)
            }
            InputEvent::Wheel { dx, dy } => writer.u8(WHEEL).i32(dx).i32(dy),
            InputEvent::Scroll { dx, dy } => writer.u8(SCROLL).f32(dx).f32(dy),
            InputEvent::ReleaseAll => writer.u8(RELEASE_ALL),
        };
    }

    fn read(reader: &mut Reader<'_>) -> Result<InputEvent, DecodeError> {
        Ok(match reader.u8()? {
            KEY => InputEvent::Key {
                code: reader.u16()?,
                pressed: reader.bool()?,
            },
            BUTTON => InputEvent::Button {
                button: Button::from_wire(reader.u8()?)?,
                pressed: reader.bool()?,
            },
            WHEEL => InputEvent::Wheel {
                dx: reader.i32()?,
                dy: reader.i32()?,
            },
            SCROLL => InputEvent::Scroll {
                dx: reader.f32()?,
                dy: reader.f32()?,
            },
            RELEASE_ALL => InputEvent::ReleaseAll,
            other => {
                return Err(DecodeError::InvalidValue {
                    field: "input event",
                    value: u64::from(other),
                });
            }
        })
    }
}
