use crate::error::{Error, Result};

const DISPLAY: u8 = 0x6E;
const HOST: u8 = 0x51;
const REPLY_HOST: u8 = 0x50;
const LENGTH_FLAG: u8 = 0x80;
const GET_VCP: u8 = 0x01;
const VCP_REPLY: u8 = 0x02;
const SET_VCP: u8 = 0x03;
const REPLY_LENGTH: u8 = 8;
const NO_ERROR: u8 = 0x00;
const UNSUPPORTED: u8 = 0x01;

pub const VCP_REPLY_SIZE: usize = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Vcp(u8);

impl Vcp {
    pub const LUMINANCE: Vcp = Vcp(0x10);

    #[must_use]
    pub const fn new(code: u8) -> Vcp {
        Vcp(code)
    }

    #[must_use]
    pub const fn code(self) -> u8 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub current: u16,
    pub maximum: u16,
}

impl Reading {
    #[must_use]
    pub fn fraction(self) -> f32 {
        match self.maximum {
            0 => 0.0,
            maximum => (f32::from(self.current) / f32::from(maximum)).clamp(0.0, 1.0),
        }
    }
}

#[must_use]
pub fn get_request(vcp: Vcp) -> Vec<u8> {
    framed([GET_VCP, vcp.code()])
}

#[must_use]
pub fn set_request(vcp: Vcp, value: u16) -> Vec<u8> {
    let [high, low] = value.to_be_bytes();
    framed([SET_VCP, vcp.code(), high, low])
}

pub fn read_reply(vcp: Vcp, reply: &[u8]) -> Result<Reading> {
    let Some((&length, _)) = reply.get(1..).and_then(<[u8]>::split_first) else {
        return Err(Error::Corrupt);
    };
    if reply.first() != Some(&DISPLAY) || length & LENGTH_FLAG == 0 {
        return Err(Error::Corrupt);
    }
    let body = usize::from(length & !LENGTH_FLAG);
    if body == 0 {
        return Err(Error::Busy);
    }
    let Some(framed) = reply.get(..body + 3) else {
        return Err(Error::Corrupt);
    };
    let (&checksum, covered) = framed.split_last().ok_or(Error::Corrupt)?;
    if covered.iter().fold(REPLY_HOST, |sum, byte| sum ^ byte) != checksum {
        return Err(Error::Corrupt);
    }
    let &[
        _,
        _,
        opcode,
        result,
        code,
        _,
        max_high,
        max_low,
        current_high,
        current_low,
    ] = covered
    else {
        return Err(Error::Corrupt);
    };
    if opcode != VCP_REPLY || length & !LENGTH_FLAG != REPLY_LENGTH || code != vcp.code() {
        return Err(Error::Corrupt);
    }
    match result {
        NO_ERROR => Ok(Reading {
            current: u16::from_be_bytes([current_high, current_low]),
            maximum: u16::from_be_bytes([max_high, max_low]),
        }),
        UNSUPPORTED => Err(Error::Unsupported(code)),
        _ => Err(Error::Corrupt),
    }
}

fn framed<const N: usize>(payload: [u8; N]) -> Vec<u8> {
    const { assert!(N < LENGTH_FLAG as usize) };
    let mut message = Vec::with_capacity(N + 3);
    message.push(HOST);
    message.push(LENGTH_FLAG | N as u8);
    message.extend_from_slice(&payload);
    let checksum = message.iter().fold(DISPLAY, |sum, byte| sum ^ byte);
    message.push(checksum);
    message
}
