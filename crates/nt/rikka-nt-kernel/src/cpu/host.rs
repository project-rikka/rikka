use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};

use super::entry::{Frame, SERVICE_COUNT};

const ARGUMENT_LIMIT: usize = 32;
const WHOLE_REGISTERS: usize = 6;
const FLOAT_REGISTERS: usize = 8;
const STACK_WORDS: usize = 12;

/// Stands between programs and a function of the host that takes something else
/// than they give.
pub trait Conversion: std::fmt::Debug + Send + Sync {
    /// Calls the function for a program with its arguments.
    fn call(&self, arguments: &[u64], function: &dyn Fn(&[u64]) -> u64) -> u64;
}

/// How a function of the host gets what programs of 64 bits give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    /// As it is.
    Direct,
    /// As it is, but for the first argument: it is zero or the address of
    /// something that has what the host takes so many bytes behind its start.
    Behind(u8),
    /// Through the conversion of the function.
    Converted,
}

/// A function of the host, by how it takes its arguments.
#[derive(Clone, Copy, Debug)]
pub struct HostFunction {
    /// Finds it by its name once a program calls it first.
    pub find: fn(&'static str) -> Option<*const ()>,
    pub count: u8,
    /// Bits for the arguments that are floating point numbers.
    pub floats: u32,
    /// Bits for the arguments of 64 bits, which take two words on the stack of
    /// programs of 32 bits.
    pub longs: u32,
    /// Bits for the arguments that are always zero for the host.
    pub ignored: u32,
    pub manner: Manner,
    /// What programs of 32 bits call it through, if they cannot do so as they
    /// are.
    pub conversion: Option<&'static dyn Conversion>,
}

static ADDRESSES: [AtomicPtr<()>; SERVICE_COUNT] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; SERVICE_COUNT];
static SHAPES: [AtomicU64; SERVICE_COUNT] = [const { AtomicU64::new(0) }; SERVICE_COUNT];

#[derive(Clone, Copy)]
struct Shape {
    floats: u32,
    count: u8,
    behind: u8,
}

impl Shape {
    fn pack(self) -> u64 {
        let [a, b, c, d] = self.floats.to_le_bytes();
        u64::from_le_bytes([a, b, c, d, self.count, self.behind, 0, 0])
    }

    fn unpack(packed: u64) -> Self {
        let [a, b, c, d, count, behind, ..] = packed.to_le_bytes();
        Self {
            floats: u32::from_le_bytes([a, b, c, d]),
            count,
            behind,
        }
    }

    unsafe fn first(self, given: u64) -> u64 {
        if self.behind == 0 || given == 0 {
            return given;
        }
        unsafe { ((given + u64::from(self.behind)) as *const u64).read() }
    }
}

type Narrow = unsafe extern "sysv64" fn(u64, u64, u64, u64) -> u64;

type Wide = unsafe extern "sysv64" fn(
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    f64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
) -> u64;

impl HostFunction {
    fn settle(&self, number: usize, name: &'static str) -> Option<*const ()> {
        let address = (self.find)(name)?;
        SHAPES[number].store(self.shape().pack(), Ordering::Relaxed);
        ADDRESSES[number].store(address.cast_mut(), Ordering::Release);
        Some(address)
    }

    pub(super) fn answer(&self, frame: &mut Frame, name: &'static str) -> u64 {
        if frame.is_compat() {
            return forward_compat(self, frame, name);
        }
        if self.settle(frame.number as usize, name).is_none() {
            tracing::warn!(name, "the host has no such function");
            return 0;
        }
        if self.is_forwarded() {
            unsafe { forward(frame) }
        } else {
            unsafe { self.forward_changed(frame) }
        }
    }

    /// Whether programs of 64 bits need nothing but [`forward_found`] once it
    /// is found.
    pub(super) fn is_forwarded(&self) -> bool {
        self.ignored == 0 && self.manner != Manner::Converted
    }

    fn shape(&self) -> Shape {
        Shape {
            floats: self.floats,
            count: self.count,
            behind: match self.manner {
                Manner::Behind(behind) => behind,
                Manner::Direct | Manner::Converted => 0,
            },
        }
    }

    unsafe fn forward_changed(&self, frame: &Frame) -> u64 {
        let mut arguments = unsafe { gather(frame, self.shape()) };
        for (index, argument) in arguments.iter_mut().enumerate() {
            if self.ignored & 1 << index != 0 {
                *argument = 0;
            }
        }
        let address = ADDRESSES[frame.number as usize].load(Ordering::Acquire);
        let call = |arguments: &[u64]| unsafe { call(address, arguments, self.floats) };
        let arguments = &arguments[..self.count.into()];
        match self.conversion.filter(|_| self.manner == Manner::Converted) {
            Some(conversion) => conversion.call(arguments, &call),
            None => call(arguments),
        }
    }
}

fn forward_compat(function: &HostFunction, frame: &mut Frame, name: &'static str) -> u64 {
    let mut arguments = [0; ARGUMENT_LIMIT];
    let mut at = 0;
    let count = usize::from(function.count);
    for (index, argument) in arguments.iter_mut().enumerate().take(count) {
        let bit = 1 << index;
        let mut value = frame.argument(at).unwrap_or_default();
        at += 1;
        if function.longs & bit != 0 {
            value |= frame.argument(at).unwrap_or_default() << 32;
            at += 1;
        }
        if function.ignored & bit == 0 {
            *argument = value;
        }
    }
    let number = frame.number as usize;
    let known = ADDRESSES[number].load(Ordering::Acquire).cast_const();
    let address = (!known.is_null())
        .then_some(known)
        .or_else(|| function.settle(number, name));
    let arguments = &arguments[..count];
    let answer = match address {
        Some(address) => {
            let call =
                |arguments: &[u64]| unsafe { call(address.cast_mut(), arguments, function.floats) };
            match function.conversion {
                Some(conversion) => conversion.call(arguments, &call),
                None => call(arguments),
            }
        }
        None => {
            tracing::warn!(name, "the host has no such function");
            0
        }
    };
    frame.drop_arguments(at);
    answer
}

unsafe fn gather(frame: &Frame, shape: Shape) -> [u64; ARGUMENT_LIMIT] {
    let mut arguments = [0; ARGUMENT_LIMIT];
    let count = usize::from(shape.count);
    let registers = frame.registers();
    let (first, rest) = arguments[..count].split_at_mut(count.min(registers.len()));
    first.copy_from_slice(&registers[..first.len()]);
    let stack = frame.stack_arguments();
    for (index, argument) in rest.iter_mut().enumerate() {
        *argument = unsafe { stack.add(index).read() };
    }
    arguments[0] = unsafe { shape.first(arguments[0]) };
    arguments
}

unsafe fn call(address: *mut (), arguments: &[u64], floats: u32) -> u64 {
    let mut wholes = [0; WHOLE_REGISTERS + STACK_WORDS];
    let mut reals = [0.0; FLOAT_REGISTERS];
    let (mut whole_count, mut real_count) = (0, 0);
    for (index, argument) in arguments.iter().enumerate() {
        if floats & 1 << index != 0 && real_count < FLOAT_REGISTERS {
            reals[real_count] = f64::from_bits(*argument);
            real_count += 1;
        } else {
            wholes[whole_count] = *argument;
            whole_count += 1;
        }
    }
    let function: Wide = unsafe { std::mem::transmute(address) };
    let [a, b, c, d, e, f, s @ ..] = wholes;
    let [t, u, v, w, x, y, z, r] = reals;
    unsafe {
        function(
            a, b, c, d, e, f, t, u, v, w, x, y, z, r, s[0], s[1], s[2], s[3], s[4], s[5], s[6],
            s[7], s[8], s[9], s[10], s[11],
        )
    }
}

pub(super) unsafe extern "sysv64" fn forward_found(frame: &mut Frame) -> u64 {
    unsafe { forward(frame) }
}

unsafe fn forward(frame: &Frame) -> u64 {
    let number = frame.number as usize;
    let address = ADDRESSES[number].load(Ordering::Acquire);
    let shape = Shape::unpack(SHAPES[number].load(Ordering::Relaxed));
    let registers = frame.registers();
    if usize::from(shape.count) <= registers.len() && shape.floats == 0 {
        let function: Narrow = unsafe { std::mem::transmute(address) };
        let [a, b, c, d] = *registers;
        return unsafe { function(shape.first(a), b, c, d) };
    }
    let arguments = unsafe { gather(frame, shape) };
    unsafe { call(address, &arguments[..shape.count.into()], shape.floats) }
}
