use rikka_nt_ring0_abi::Service;

use super::text::whole_len;
use crate::machine;
use crate::status::{INVALID_PARAMETER, SUCCESS};

unsafe fn convert(
    service: Service,
    flags: u32,
    name: *const u16,
    len: i32,
    to: *mut u16,
    room: *mut i32,
) -> u32 {
    const ENDS_WITH_ZERO: i32 = -1;
    if name.is_null() || room.is_null() || len < ENDS_WITH_ZERO {
        return INVALID_PARAMETER;
    }
    unsafe {
        let ends_with_zero = len == ENDS_WITH_ZERO;
        let len = if ends_with_zero {
            whole_len(name) as u64
        } else {
            len as u64
        };
        let Ok(given_room) = u32::try_from(room.read()) else {
            return INVALID_PARAMETER;
        };
        let letters_room = given_room.saturating_sub(ends_with_zero.into());
        if given_room != 0 && (to.is_null() || letters_room == 0) {
            return INVALID_PARAMETER;
        }
        let rest = u64::from(flags) << 32 | u64::from(letters_room);
        match machine::serve(service, [name as u64, len, to as u64, rest]) {
            Ok(written) => {
                if ends_with_zero && given_room != 0 {
                    to.add(written as usize).write(0);
                }
                room.write(written as i32 + i32::from(ends_with_zero));
                SUCCESS
            }
            Err(status) => status,
        }
    }
}

pub(super) unsafe extern "win64" fn prepare(
    flags: u32,
    name: *const u16,
    len: i32,
    to: *mut u16,
    room: *mut i32,
) -> u32 {
    unsafe { convert(Service::PrepareDomain, flags, name, len, to, room) }
}

pub(super) unsafe extern "win64" fn decode(
    flags: u32,
    name: *const u16,
    len: i32,
    to: *mut u16,
    room: *mut i32,
) -> u32 {
    unsafe { convert(Service::DecodeDomain, flags, name, len, to, room) }
}
