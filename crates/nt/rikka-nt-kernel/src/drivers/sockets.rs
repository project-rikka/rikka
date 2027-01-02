use rikka_nt_abi::NtStatus;
use rikka_nt_image::FlatImage;

use super::library::jump_to;
use super::loader::damaged;

pub(super) const FILE: &str = "afd.sys";
pub(super) const PATH: &str = "\\SystemRoot\\System32\\drivers\\afd.sys";
pub(super) const ROUTINES: [&str; 2] = ["RkAttachSockets", "RkDetachSockets"];

const CALL_LEN: usize = 21;

fn call_to([a, b, c, d, e, f, g, h]: [u8; 8]) -> [u8; CALL_LEN] {
    [
        0x48, 0x83, 0xec, 0x28, 0x48, 0xb8, a, b, c, d, e, f, g, h, 0xff, 0xd0, 0x48, 0x83, 0xc4,
        0x28, 0xc3,
    ]
}

pub(super) fn lead_to_kernel(
    image: &mut FlatImage,
    routines: [u64; 2],
    registrar: u64,
) -> Result<(), NtStatus> {
    let mut code = Vec::new();
    for routine in routines {
        code.extend(jump_to(routine));
    }
    code.extend(call_to(registrar.to_le_bytes()));
    let place = image.headers().entry_point;
    image.patch(place, &code).map_err(damaged)
}
