//! Where debuggers find what a thread entered our kernel with.

/// How far before its environment block a thread has what the kernel keeps of it.
pub const BLOCK_BEFORE_ENVIRONMENT: usize = 0x1000;

/// Offset in that block of the address of the [`frame`].
pub const FRAME: usize = 0x08;

/// Offsets in the registers a thread entered with.
pub mod frame {
    pub const NUMBER: usize = 0x00;
    /// `rbx`, `rbp`, `rsi`, `rdi` and `r12` to `r15`.
    pub const LASTING: usize = 0x08;
    pub const RSP: usize = 0x48;
    pub const RIP: usize = 0x50;
    /// `r10`, `rdx`, `r8` and `r9`.
    pub const ARGUMENTS: usize = 0x58;
}
