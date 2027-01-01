use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::{DONE, Reply, User};

use super::displays::{modes, refresh_matches};
use crate::display::FULL_DEPTH;
use crate::session::Session;

const INVALID_PARAMETER: NtStatus = NtStatus(0xc000_000d);
const NOT_SUPPORTED: NtStatus = NtStatus(0xc000_00bb);

pub(super) fn set(count: u32, ways: User<u8>, flags: u32) -> Reply {
    const EXTERNAL: u32 = 0x08;
    const TOPOLOGIES: u32 = 0x0f;
    const TAKES_GIVEN: u32 = 0x20;
    const ONLY_CHECKS: u32 = 0x40;
    const APPLIES: u32 = 0x80;
    const WIDTH: usize = 0x7c;
    const HEIGHT: usize = 0x80;
    const REFRESH: usize = 0xc4;
    const MILLI: u64 = 1000;
    let session = Session::current()?;
    let applies = flags & APPLIES != 0;
    if applies == (flags & ONLY_CHECKS != 0) {
        return Err(INVALID_PARAMETER);
    }
    if flags & TAKES_GIVEN == 0 {
        return match flags & TOPOLOGIES {
            0 => Err(INVALID_PARAMETER),
            wanted if wanted & EXTERNAL != 0 => {
                if applies {
                    session.choose_screen(None, FULL_DEPTH);
                }
                DONE
            }
            _ => Err(NOT_SUPPORTED),
        };
    }
    if count == 0 || ways.address() == 0 {
        return Err(INVALID_PARAMETER);
    }
    if count > 1 {
        return Err(NOT_SUPPORTED);
    }
    let word = |at: usize| ways.byte_offset(at).cast::<u32>().read();
    let size = (word(WIDTH)? as i32, word(HEIGHT)? as i32);
    let (numerator, denominator) = (word(REFRESH)?, word(REFRESH + 4)?);
    let refresh = match denominator {
        0 => None,
        denominator => Some((u64::from(numerator) * MILLI / u64::from(denominator)) as u32),
    };
    let known = modes(session.display.own_screen());
    let found = known
        .iter()
        .filter(|mode| (mode.width, mode.height) == size)
        .rfind(|mode| refresh.is_none_or(|refresh| refresh_matches(mode.refresh, refresh)));
    let found = found.ok_or(NOT_SUPPORTED)?;
    if applies {
        session.choose_screen(Some(*found), session.display.depth());
    }
    DONE
}

pub(super) fn set_device(packet: User<u8>) -> Reply {
    const HEADER_LEN: usize = 20;
    const PERSISTENCE: u32 = 5;
    const VIRTUAL_RESOLUTION: u32 = 8;
    const ADVANCED_COLOR: u32 = 10;
    const HDR: u32 = 16;
    const WIDE_COLOR: u32 = 18;
    let [kind, len] = packet.cast::<[u32; 2]>().read()?;
    if (len as usize) < HEADER_LEN + size_of::<u32>() {
        return Err(INVALID_PARAMETER);
    }
    let wanted = packet.byte_offset(HEADER_LEN).cast::<u32>().read()?;
    match kind {
        VIRTUAL_RESOLUTION => DONE,
        PERSISTENCE | ADVANCED_COLOR | HDR | WIDE_COLOR if wanted & 1 == 0 => DONE,
        PERSISTENCE | ADVANCED_COLOR | HDR | WIDE_COLOR => Err(NOT_SUPPORTED),
        _ => Err(INVALID_PARAMETER),
    }
}
