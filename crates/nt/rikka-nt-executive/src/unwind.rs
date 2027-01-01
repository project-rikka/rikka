use core::convert::Infallible;
use core::mem::{offset_of, size_of};
use core::ptr;

/// Everything a processor has in its registers, as Windows lays it out.
#[derive(Clone, Copy, Debug)]
#[repr(C, align(16))]
pub struct Context {
    pub homes: [u64; 6],
    pub flags: u32,
    pub floating_control: u32,
    pub segments: [u16; 6],
    pub processor_flags: u32,
    pub debug: [u64; 6],
    /// From `rax` on, in the order instructions number them.
    pub registers: [u64; 16],
    pub rip: u64,
    /// What `fxsave` stores.
    pub floating: [u64; 64],
    pub vectors: [u64; 52],
    pub vector_control: u64,
    pub debug_control: [u64; 5],
}

/// Number of the stack pointer among the registers.
pub const STACK: usize = 4;

const FIRST_VECTOR: usize = 0xa0 / 8;

const _: () = {
    assert!(size_of::<Context>() == 0x4d0);
    assert!(offset_of!(Context, registers) == 0x78);
    assert!(offset_of!(Context, rip) == 0xf8);
    assert!(offset_of!(Context, floating) == 0x100);
};

impl Context {
    /// A context of nothing but zeros.
    pub const EMPTY: Self = Self {
        homes: [0; 6],
        flags: 0,
        floating_control: 0,
        segments: [0; 6],
        processor_flags: 0,
        debug: [0; 6],
        registers: [0; 16],
        rip: 0,
        floating: [0; 64],
        vectors: [0; 52],
        vector_control: 0,
        debug_control: [0; 5],
    };

    fn set_vector(&mut self, number: usize, value: [u64; 2]) {
        self.floating[FIRST_VECTOR + number * 2..][..2].copy_from_slice(&value);
    }
}

/// Where a function is and where it is told how to leave it, counted from the
/// beginning of its image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Function {
    pub begin: u32,
    pub end: u32,
    pub unwinding: u32,
}

/// Finds the function an address is in, in a table sorted by address.
#[must_use]
pub fn find_function(table: &[Function], address: u32) -> Option<&Function> {
    let after = table.partition_point(|function| function.begin <= address);
    let found = table.get(after.checked_sub(1)?)?;
    (address < found.end).then_some(found)
}

/// Which handlers are wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Wanted {
    /// Those for exceptions.
    ForExceptions = 1,
    /// Those for unwinding.
    ForUnwinding = 2,
}

/// The handler of a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handler {
    pub address: u64,
    /// The address of what it is to know.
    pub data: u64,
}

/// What was learned by leaving a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left {
    /// The address that stands for the call of the function.
    pub frame: u64,
    pub handler: Option<Handler>,
}

/// Where the stack and the code of a function are read from.
pub trait Memory {
    type Error;

    /// The bytes at an address.
    fn bytes<const N: usize>(&self, address: u64) -> Result<[u8; N], Self::Error>;
}

/// The memory of this program, read where it lies.
#[derive(Debug)]
pub struct Own(());

impl Own {
    /// # Safety
    ///
    /// Everything that is read through it must be readable: the stack of a
    /// context that is left and the image its function lies in.
    #[must_use]
    pub unsafe fn new() -> Self {
        Self(())
    }
}

impl Memory for Own {
    type Error = Infallible;

    fn bytes<const N: usize>(&self, address: u64) -> Result<[u8; N], Infallible> {
        Ok(unsafe { ptr::read_unaligned(address as *const [u8; N]) })
    }
}

const IS_CHAINED: u8 = 4;
const HEADER_LEN: u64 = 4;

const PUSH: u8 = 0;
const ALLOCATE_MUCH: u8 = 1;
const ALLOCATE: u8 = 2;
const SET_FRAME: u8 = 3;
const SAVE: u8 = 4;
const SAVE_FAR: u8 = 5;
const EPILOGUE: u8 = 6;
const SAVE_VECTOR: u8 = 8;
const SAVE_VECTOR_FAR: u8 = 9;
const PUSH_MACHINE_FRAME: u8 = 10;

#[derive(Clone, Copy)]
struct Info {
    address: u64,
    version: u8,
    flags: u8,
    prologue: u8,
    count: u8,
    frame_register: usize,
    frame_offset: u64,
}

#[derive(Clone, Copy)]
struct Code {
    at: u8,
    operation: u8,
    info: u8,
}

fn byte<M: Memory>(memory: &M, address: u64) -> Result<u8, M::Error> {
    memory.bytes(address).map(u8::from_le_bytes)
}

fn relative<M: Memory>(memory: &M, address: u64) -> Result<i64, M::Error> {
    let bytes = memory.bytes(address)?;
    Ok(i32::from_le_bytes(bytes).into())
}

fn double<M: Memory>(memory: &M, address: u64) -> Result<u32, M::Error> {
    memory.bytes(address).map(u32::from_le_bytes)
}

fn word<M: Memory>(memory: &M, address: u64) -> Result<u64, M::Error> {
    memory.bytes(address).map(u64::from_le_bytes)
}

fn words<M: Memory>(memory: &M, address: u64) -> Result<[u64; 2], M::Error> {
    Ok([word(memory, address)?, word(memory, address + 8)?])
}

fn function_at<M: Memory>(memory: &M, address: u64) -> Result<Function, M::Error> {
    Ok(Function {
        begin: double(memory, address)?,
        end: double(memory, address + 4)?,
        unwinding: double(memory, address + 8)?,
    })
}

impl Info {
    fn read<M: Memory>(memory: &M, address: u64) -> Result<Self, M::Error> {
        let [first, prologue, count, frame] = memory.bytes(address)?;
        Ok(Self {
            address,
            version: first & 7,
            flags: first >> 3,
            prologue,
            count,
            frame_register: usize::from(frame & 15),
            frame_offset: u64::from(frame >> 4) * 16,
        })
    }

    fn half<M: Memory>(&self, memory: &M, index: u8) -> Result<u16, M::Error> {
        let at = self.address + HEADER_LEN + u64::from(index) * 2;
        memory.bytes(at).map(u16::from_le_bytes)
    }

    fn code<M: Memory>(&self, memory: &M, index: u8) -> Result<Code, M::Error> {
        let [at, operation] = self.half(memory, index)?.to_le_bytes();
        Ok(Code {
            at,
            operation: operation & 15,
            info: operation >> 4,
        })
    }

    fn far<M: Memory>(&self, memory: &M, index: u8) -> Result<u64, M::Error> {
        let (low, high) = (self.half(memory, index)?, self.half(memory, index + 1)?);
        Ok(u64::from(low) | u64::from(high) << 16)
    }

    fn after_codes(&self) -> u64 {
        self.address + HEADER_LEN + u64::from(self.count.next_multiple_of(2)) * 2
    }

    fn slots(&self, code: Code) -> u8 {
        match (code.operation, code.info) {
            (ALLOCATE_MUCH, 0) | (SAVE | SAVE_VECTOR, _) => 2,
            (ALLOCATE_MUCH | SAVE_FAR | SAVE_VECTOR_FAR, _) => 3,
            _ => 1,
        }
    }

    fn has_frame<M: Memory>(&self, memory: &M, offset: u64) -> Result<bool, M::Error> {
        if self.frame_register == 0 {
            return Ok(false);
        }
        if offset >= u64::from(self.prologue) || self.flags & IS_CHAINED != 0 {
            return Ok(true);
        }
        let mut index = 0;
        while index < self.count {
            let code = self.code(memory, index)?;
            if code.operation == SET_FRAME {
                return Ok(offset >= u64::from(code.at));
            }
            index += self.slots(code);
        }
        Ok(false)
    }

    fn frame<M: Memory>(
        &self,
        memory: &M,
        offset: Option<u64>,
        context: &Context,
    ) -> Result<u64, M::Error> {
        let has_frame = match offset {
            Some(offset) => self.has_frame(memory, offset)?,
            None => self.frame_register != 0,
        };
        Ok(if has_frame {
            context.registers[self.frame_register].wrapping_sub(self.frame_offset)
        } else {
            context.registers[STACK]
        })
    }

    fn undo<M: Memory>(
        &self,
        memory: &M,
        offset: Option<u64>,
        saves: u64,
        context: &mut Context,
    ) -> Result<bool, M::Error> {
        let mut has_machine_frame = false;
        let mut index = 0;
        while index < self.count {
            let code = self.code(memory, index)?;
            let next = index + self.slots(code);
            let is_done = offset.is_none_or(|offset| offset >= u64::from(code.at));
            if !is_done || code.operation == EPILOGUE {
                index = next;
                continue;
            }
            let stack = context.registers[STACK];
            let register = usize::from(code.info);
            match code.operation {
                PUSH => {
                    context.registers[register] = word(memory, stack)?;
                    context.registers[STACK] = stack + 8;
                }
                ALLOCATE_MUCH => {
                    let len = match code.info {
                        0 => u64::from(self.half(memory, index + 1)?) * 8,
                        _ => self.far(memory, index + 1)?,
                    };
                    context.registers[STACK] = stack + len;
                }
                ALLOCATE => {
                    context.registers[STACK] = stack + u64::from(code.info) * 8 + 8;
                }
                SET_FRAME => {
                    let frame = context.registers[self.frame_register];
                    context.registers[STACK] = frame.wrapping_sub(self.frame_offset);
                }
                SAVE => {
                    let at = u64::from(self.half(memory, index + 1)?) * 8;
                    context.registers[register] = word(memory, saves + at)?;
                }
                SAVE_FAR => {
                    let at = self.far(memory, index + 1)?;
                    context.registers[register] = word(memory, saves + at)?;
                }
                SAVE_VECTOR => {
                    let at = u64::from(self.half(memory, index + 1)?) * 16;
                    context.set_vector(register, words(memory, saves + at)?);
                }
                SAVE_VECTOR_FAR => {
                    let at = self.far(memory, index + 1)?;
                    context.set_vector(register, words(memory, saves + at)?);
                }
                PUSH_MACHINE_FRAME => {
                    let frame = stack + u64::from(code.info) * 8;
                    context.rip = word(memory, frame)?;
                    context.registers[STACK] = word(memory, frame + 24)?;
                    has_machine_frame = true;
                }
                _ => {}
            }
            index = next;
        }
        Ok(has_machine_frame)
    }
}

const WIDE_PREFIX: u8 = 0x48;
const REGISTER_PREFIX: u8 = 0x41;

fn leaves_through_epilogue<M: Memory>(
    memory: &M,
    image: u64,
    function: &Function,
    info: &Info,
    context: &mut Context,
) -> Result<bool, M::Error> {
    let mut at = context.rip;
    let mut undone = *context;
    let byte = |at: u64| byte(memory, at);
    let stack = &mut undone.registers[STACK];
    match [byte(at)?, byte(at + 1)?, byte(at + 2)?] {
        [WIDE_PREFIX, 0x83, 0xc4] => {
            *stack = stack.wrapping_add_signed(i64::from(byte(at + 3)? as i8));
            at += 4;
        }
        [WIDE_PREFIX, 0x81, 0xc4] => {
            *stack = stack.wrapping_add_signed(relative(memory, at + 3)?);
            at += 7;
        }
        [prefix @ (0x48 | 0x49), 0x8d, form]
            if info.frame_register != 0
                && usize::from(form & 7) | usize::from(prefix & 1) << 3 == info.frame_register
                && form >> 3 & 7 == STACK as u8 =>
        {
            let frame = context.registers[info.frame_register];
            let (offset, len) = match form >> 6 {
                0 => (0, 3),
                1 => (i64::from(byte(at + 3)? as i8), 4),
                2 => (relative(memory, at + 3)?, 7),
                _ => return Ok(false),
            };
            *stack = frame.wrapping_add_signed(offset);
            at += len;
        }
        _ => {}
    }
    loop {
        let (register, len) = match [byte(at)?, byte(at + 1)?] {
            [pop @ 0x58..=0x5f, _] => (pop & 7, 1),
            [REGISTER_PREFIX, pop @ 0x58..=0x5f] => (pop & 7 | 8, 2),
            _ => break,
        };
        let stack = undone.registers[STACK];
        undone.registers[usize::from(register)] = word(memory, stack)?;
        undone.registers[STACK] = stack + 8;
        at += len;
    }
    let leaves_to = |target: u64| {
        let within = target.wrapping_sub(image);
        let is_inside = within >= function.begin.into() && within < function.end.into();
        !is_inside || within == function.begin.into() && info.flags & IS_CHAINED == 0
    };
    let is_end = match [byte(at)?, byte(at + 1)?, byte(at + 2)?] {
        [0xc3 | 0xc2, ..] | [0xf3, 0xc3, _] | [0xff, 0x25, _] => true,
        [0x48..=0x4f, 0xff, form] => form >> 3 & 7 == 4,
        [0xeb, offset, _] => leaves_to((at + 2).wrapping_add_signed(i64::from(offset as i8))),
        [0xe9, ..] => leaves_to((at + 5).wrapping_add_signed(relative(memory, at + 1)?)),
        _ => false,
    };
    if is_end {
        *context = undone;
        leave_leaf(memory, context)?;
    }
    Ok(is_end)
}

/// Leaves a function that has no entry in the table of its image, because it
/// changes nothing.
pub fn leave_leaf<M: Memory>(memory: &M, context: &mut Context) -> Result<(), M::Error> {
    let stack = context.registers[STACK];
    context.rip = word(memory, stack)?;
    context.registers[STACK] = stack + 8;
    Ok(())
}

/// Changes a context from within a function to what it is after the function
/// returned.
///
/// The image must lie at its address, and the stack of the context must be that
/// of the function.
pub fn leave<M: Memory>(
    memory: &M,
    image: u64,
    function: &Function,
    wanted: Wanted,
    context: &mut Context,
) -> Result<Left, M::Error> {
    const IS_INDIRECT: u32 = 1;
    let mut function = *function;
    if function.unwinding & IS_INDIRECT != 0 {
        function = function_at(memory, image + u64::from(function.unwinding & !IS_INDIRECT))?;
    }
    let first = Info::read(memory, image + u64::from(function.unwinding))?;
    let offset = context.rip - image - u64::from(function.begin);
    let frame = first.frame(memory, Some(offset), context)?;
    let is_in_prologue = offset < u64::from(first.prologue);
    if !is_in_prologue && leaves_through_epilogue(memory, image, &function, &first, context)? {
        return Ok(Left {
            frame,
            handler: None,
        });
    }
    let mut has_machine_frame = first.undo(memory, Some(offset), frame, context)?;
    let mut info = first;
    while info.flags & IS_CHAINED != 0 {
        let before = function_at(memory, info.after_codes())?;
        info = Info::read(memory, image + u64::from(before.unwinding))?;
        let saves = info.frame(memory, None, context)?;
        has_machine_frame |= info.undo(memory, None, saves, context)?;
    }
    if !has_machine_frame {
        leave_leaf(memory, context)?;
    }
    let has_handler = first.flags & wanted as u8 != 0 && !is_in_prologue;
    let known_version = matches!(first.version, 1 | 2);
    let handler = if has_handler && known_version && first.flags & IS_CHAINED == 0 {
        let at = first.after_codes();
        Some(Handler {
            address: image + u64::from(double(memory, at)?),
            data: at + 4,
        })
    } else {
        None
    };
    Ok(Left { frame, handler })
}
