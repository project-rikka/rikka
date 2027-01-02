use super::{Filter, WM_DISPATCH_NOTIFY, WM_PAINT, WM_TIMER};

pub(crate) const KEY: u32 = 0x0001;
pub(crate) const MOTION: u32 = 0x0002;
pub(crate) const BUTTON: u32 = 0x0004;
pub(crate) const POSTED: u32 = 0x0008;
pub(crate) const TIMER: u32 = 0x0010;
pub(crate) const PAINT: u32 = 0x0020;
pub(crate) const SENT: u32 = 0x0040;
pub(crate) const ANY_POSTED: u32 = 0x0100;
pub(crate) const RAW: u32 = 0x0400;
pub(crate) const ALL: u32 = 0x1dff;

pub(super) fn of(filter: &Filter) -> u32 {
    const KEYS: (u32, u32) = (0x0100, 0x0109);
    const MOUSE: (u32, u32) = (0x0200, 0x020e);
    const FRAME_MOUSE: (u32, u32) = (0x00a0, 0x00ad);
    const POINTER: (u32, u32) = (0x0240, 0x024f);
    const RAW_INPUT: (u32, u32) = (0x00fe, 0x00ff);
    if filter.first == 0 && filter.last == 0 {
        return filter.kinds;
    }
    let has = |(first, last)| filter.first <= last && first <= filter.last;
    let mut kinds = POSTED;
    if has(KEYS) || has((WM_DISPATCH_NOTIFY, WM_DISPATCH_NOTIFY)) {
        kinds |= KEY;
    }
    if [MOUSE, FRAME_MOUSE, POINTER].into_iter().any(has) {
        kinds |= MOTION | BUTTON;
    }
    if has(RAW_INPUT) {
        kinds |= RAW;
    }
    if has((WM_TIMER, WM_TIMER)) {
        kinds |= TIMER;
    }
    if has((WM_PAINT, WM_PAINT)) {
        kinds |= PAINT;
    }
    kinds & filter.kinds
}
