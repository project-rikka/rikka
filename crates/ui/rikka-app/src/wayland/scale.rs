use rikka_wayland::Scale;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SurfaceSize {
    pub(crate) logical: (u32, u32),
    pub(crate) scale: Scale,
}

pub(crate) fn signed(logical: u32) -> i32 {
    i32::try_from(logical).unwrap_or(i32::MAX)
}
