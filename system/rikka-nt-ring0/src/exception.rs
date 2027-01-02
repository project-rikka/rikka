use core::arch::{asm, global_asm, naked_asm};
use core::mem::{MaybeUninit, offset_of, size_of, transmute};
use core::ptr;
use core::slice;

use rikka_nt_executive::unwind::{
    Context, Function, Handler, Left, Own, STACK, Wanted, leave, leave_leaf,
};
use rikka_nt_ring0_abi::selector;

use crate::module::Module;
use crate::panic::stop;
use crate::thread::Thread;
use crate::{log, module};

const WHOLE_CONTEXT: u32 = 0x0010_000b;
const MOST_PARAMETERS: usize = 15;
const UNHANDLED: u64 = 0x1e;

mod flag {
    pub(super) const NOT_CONTINUABLE: u32 = 1;
    pub(super) const UNWINDS: u32 = 2;
    pub(super) const UNWINDS_TO_THE_END: u32 = 4;
    pub(super) const IS_TARGET: u32 = 0x20;
    pub(super) const ANY_UNWINDING: u32 = 0x66;
}

const CONTINUE_EXECUTION: u32 = 0;
const CONTINUE_SEARCH: u32 = 1;

const EXECUTES_HANDLER: u32 = 1;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Record {
    code: u32,
    flags: u32,
    next: *mut Record,
    address: u64,
    count: u32,
    parameters: [u64; MOST_PARAMETERS],
}

const _: () = assert!(size_of::<Record>() == 0x98);

impl Record {
    pub(crate) fn new(code: u32, address: u64, parameters: &[u64]) -> Self {
        let mut record = Self {
            code,
            flags: 0,
            next: ptr::null_mut(),
            address,
            count: parameters.len() as u32,
            parameters: [0; MOST_PARAMETERS],
        };
        record.parameters[..parameters.len()].copy_from_slice(parameters);
        record
    }
}

#[repr(C)]
pub(crate) struct Dispatch {
    address: u64,
    image: u64,
    function: *const Function,
    frame: u64,
    target: u64,
    context: *mut Context,
    handler: u64,
    data: u64,
    history: u64,
    scope: u32,
    reserved: u32,
}

#[repr(C)]
struct Pointers {
    record: *mut Record,
    context: *mut Context,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Scope {
    begin: u32,
    end: u32,
    handler: u32,
    target: u32,
}

type Routine = unsafe extern "win64" fn(*mut Record, u64, *mut Context, *mut Dispatch) -> u32;
type Filter = unsafe extern "win64" fn(*mut Pointers, u64) -> i32;
type Finally = unsafe extern "win64" fn(u8, u64);

struct Step {
    left: Left,
    image: u64,
    function: *const Function,
}

pub(crate) struct Crossing {
    onward: *const Context,
    handling: *const Dispatch,
    above: *mut Crossing,
}

impl Crossing {
    fn new(onward: *const Context, handling: *const Dispatch) -> Self {
        Self {
            onward,
            handling,
            above: ptr::null_mut(),
        }
    }

    unsafe fn begin(this: *mut Self) {
        unsafe {
            let thread = Thread::current();
            (*this).above = (*thread).crossings;
            (*thread).crossings = this;
        }
    }

    unsafe fn leave_below(stack: u64) {
        unsafe {
            let thread = Thread::current();
            while let Some(crossing) = (*thread).crossings.as_ref()
                && ptr::from_ref(crossing) as u64 <= stack
            {
                (*thread).crossings = crossing.above;
            }
        }
    }

    unsafe fn above<'a>(stack: u64) -> Option<&'a Self> {
        unsafe {
            let mut at = (*Thread::current()).crossings;
            while at as u64 <= stack {
                at = at.as_ref()?.above;
            }
            at.as_ref()
        }
    }

    unsafe fn scope(&self) -> u32 {
        unsafe { self.handling.as_ref() }.map_or(0, |handling| handling.scope)
    }
}

pub(crate) unsafe fn apart<T>(act: impl FnOnce() -> T) -> T {
    unsafe {
        let thread = Thread::current();
        let crossings = ptr::replace(&raw mut (*thread).crossings, ptr::null_mut());
        let done = act();
        (*thread).crossings = crossings;
        done
    }
}

unsafe fn cross_kernel(context: &mut Context) -> Option<(Module, u32)> {
    let mut scope = 0;
    loop {
        if let Some(module) = module::containing(context.rip) {
            return Some((module, scope));
        }
        unsafe {
            let crossing = Crossing::above(context.registers[STACK])?;
            *context = *crossing.onward;
            scope = crossing.scope();
        }
    }
}

unsafe fn step(module: &Module, context: &mut Context, wanted: Wanted) -> Step {
    let memory = unsafe { Own::new() };
    let Some(function) = module.function(context.rip) else {
        let frame = context.registers[STACK];
        let Ok(()) = leave_leaf(&memory, context);
        return Step {
            left: Left {
                frame,
                handler: None,
            },
            image: module.base,
            function: ptr::null(),
        };
    };
    let Ok(left) = leave(&memory, module.base, function, wanted, context);
    Step {
        left,
        image: module.base,
        function,
    }
}

impl Dispatch {
    const NONE: Self = Self {
        address: 0,
        image: 0,
        function: ptr::null(),
        frame: 0,
        target: 0,
        context: ptr::null_mut(),
        handler: 0,
        data: 0,
        history: 0,
        scope: 0,
        reserved: 0,
    };

    unsafe fn new(
        handler: Handler,
        step: &Step,
        within: *mut Context,
        target: u64,
        scope: u32,
    ) -> Self {
        Self {
            address: unsafe { (*within).rip },
            image: step.image,
            function: step.function,
            frame: step.left.frame,
            target,
            context: within,
            handler: handler.address,
            data: handler.data,
            scope,
            ..Self::NONE
        }
    }

    unsafe fn call(this: *mut Self, record: *mut Record, original: *mut Context) -> u32 {
        unsafe {
            let routine: Routine = transmute((*this).handler);
            routine(record, (*this).frame, original, this)
        }
    }
}

pub(crate) unsafe fn dispatch(record: &mut Record, context: &mut Context) -> ! {
    let context = &raw mut *context;
    let mut crossing = Crossing::new(context, ptr::null());
    unsafe {
        Crossing::begin(&raw mut crossing);
        let mut at = *context;
        while let Some((module, scope)) = cross_kernel(&mut at) {
            let mut within = at;
            let step = step(&module, &mut at, Wanted::ForExceptions);
            let Some(handler) = step.left.handler else {
                continue;
            };
            let mut handling = Dispatch::new(handler, &step, &raw mut within, 0, scope);
            if Dispatch::call(&raw mut handling, record, context) == CONTINUE_EXECUTION {
                if record.flags & flag::NOT_CONTINUABLE != 0 {
                    break;
                }
                restore(context);
            }
        }
        tell_of(record, &*context);
    }
    let [first, second, ..] = record.parameters;
    stop(
        UNHANDLED,
        [record.code.into(), record.address, first, second],
    );
}

fn tell_of(record: &Record, context: &Context) {
    log!("exception {:#x} at {:#x}", record.code, context.rip);
    for registers in context.registers.as_chunks::<4>().0 {
        log!("registers {registers:x?}");
    }
    let (stack, (_, end)) = (context.registers[STACK], unsafe {
        Thread::stack(Thread::current())
    });
    let words = end.saturating_sub(stack) / 8;
    let words = unsafe { slice::from_raw_parts(stack as *const u64, words.min(48) as usize) };
    for words in words.chunks(4) {
        log!("stack {words:x?}");
    }
}

pub(crate) unsafe fn unwind(
    frame: u64,
    target: u64,
    record: &mut Record,
    result: u64,
    from: &Context,
) -> ! {
    let mut at = *from;
    let mut original = *from;
    let mut within = MaybeUninit::<Context>::uninit();
    let within = within.as_mut_ptr();
    let mut handling = Dispatch::NONE;
    let handling = &raw mut handling;
    let mut crossing = Crossing::new(within, handling);
    record.flags |= flag::UNWINDS;
    if frame == 0 {
        record.flags |= flag::UNWINDS_TO_THE_END;
    }
    unsafe {
        Crossing::begin(&raw mut crossing);
        loop {
            let Some((module, scope)) = cross_kernel(&mut at) else {
                stop(UNHANDLED, [record.code.into(), at.rip, frame, target]);
            };
            within.write(at);
            let step = step(&module, &mut at, Wanted::ForUnwinding);
            let is_target = step.left.frame == frame;
            if is_target {
                record.flags |= flag::IS_TARGET;
            }
            if let Some(handler) = step.left.handler {
                handling.write(Dispatch::new(handler, &step, within, target, scope));
                Dispatch::call(handling, record, &raw mut original);
            }
            if is_target {
                (*within).registers[0] = result;
                (*within).rip = target;
                restore(within);
            }
        }
    }
}

pub(crate) unsafe extern "win64" fn handle_scopes(
    record: *mut Record,
    frame: u64,
    context: *mut Context,
    dispatch: *mut Dispatch,
) -> u32 {
    unsafe {
        let image = (*dispatch).image;
        let address = ((*dispatch).address - image) as u32;
        let table = (*dispatch).data as *const u32;
        let count = table.read_unaligned();
        let scopes = table.add(1).cast::<Scope>();
        let unwinds = (*record).flags & flag::ANY_UNWINDING != 0;
        let is_target = (*record).flags & flag::IS_TARGET != 0;
        let target = (*dispatch).target.wrapping_sub(image);
        for index in (*dispatch).scope..count {
            let scope = scopes.add(index as usize).read_unaligned();
            if !(scope.begin..scope.end).contains(&address) {
                continue;
            }
            if !unwinds {
                if scope.target == 0 {
                    continue;
                }
                let decision = if scope.handler == EXECUTES_HANDLER {
                    1
                } else {
                    let mut pointers = Pointers { record, context };
                    let filter: Filter = transmute(image + u64::from(scope.handler));
                    filter(&raw mut pointers, frame)
                };
                if decision < 0 {
                    return CONTINUE_EXECUTION;
                }
                if decision > 0 {
                    let code = (*record).code.into();
                    let to = image + u64::from(scope.target);
                    unwind(frame, to, &mut *record, code, &*context);
                }
                continue;
            }
            let ends_here = is_target
                && (target == u64::from(scope.target)
                    || u32::try_from(target)
                        .is_ok_and(|target| (scope.begin..scope.end).contains(&target)));
            if ends_here {
                return CONTINUE_SEARCH;
            }
            if scope.target == 0 {
                (*dispatch).scope = index + 1;
                let finally: Finally = transmute(image + u64::from(scope.handler));
                finally(1, frame);
            }
        }
        CONTINUE_SEARCH
    }
}

unsafe extern "win64" fn raise_from(context: *mut Context, given: *const Record, status: u32) -> ! {
    unsafe {
        let context = &mut *context;
        let mut record = match given.as_ref() {
            Some(given) => *given,
            None => Record {
                flags: flag::NOT_CONTINUABLE,
                ..Record::new(status, 0, &[])
            },
        };
        record.address = context.rip;
        dispatch(&mut record, context)
    }
}

unsafe extern "win64" fn unwind_from(
    context: *mut Context,
    frame: u64,
    target: u64,
    record: *mut Record,
    result: u64,
) -> ! {
    const UNWIND: u32 = 0xc000_0027;
    unsafe {
        let context = &*context;
        let mut own = Record::new(UNWIND, context.rip, &[]);
        let record = record.as_mut().unwrap_or(&mut own);
        unwind(frame, target, record, result, context)
    }
}

const REGISTERS_AT: usize = offset_of!(Context, registers);
const FLOATING_AT: usize = offset_of!(Context, floating);

macro_rules! capture {
    ($to:literal, $caller:literal) => {
        concat!(
            "mov [",
            $to,
            " + {registers}], rax\n",
            "mov [",
            $to,
            " + {registers} + 8], rcx\n",
            "mov [",
            $to,
            " + {registers} + 16], rdx\n",
            "mov [",
            $to,
            " + {registers} + 24], rbx\n",
            "mov [",
            $to,
            " + {registers} + 40], rbp\n",
            "mov [",
            $to,
            " + {registers} + 48], rsi\n",
            "mov [",
            $to,
            " + {registers} + 56], rdi\n",
            "mov [",
            $to,
            " + {registers} + 64], r8\n",
            "mov [",
            $to,
            " + {registers} + 72], r9\n",
            "mov [",
            $to,
            " + {registers} + 80], r10\n",
            "mov [",
            $to,
            " + {registers} + 88], r11\n",
            "mov [",
            $to,
            " + {registers} + 96], r12\n",
            "mov [",
            $to,
            " + {registers} + 104], r13\n",
            "mov [",
            $to,
            " + {registers} + 112], r14\n",
            "mov [",
            $to,
            " + {registers} + 120], r15\n",
            "fxsave64 [",
            $to,
            " + {floating}]\n",
            "stmxcsr [",
            $to,
            " + {control}]\n",
            "mov word ptr [",
            $to,
            " + {segments}], cs\n",
            "mov word ptr [",
            $to,
            " + {segments} + 10], ss\n",
            "mov dword ptr [",
            $to,
            " + {flags}], {whole}\n",
            "pushfq\n",
            "pop rax\n",
            "mov [",
            $to,
            " + {processor_flags}], eax\n",
            "mov rax, [",
            $caller,
            "]\n",
            "mov [",
            $to,
            " + {rip}], rax\n",
            "lea rax, [",
            $caller,
            " + 8]\n",
            "mov [",
            $to,
            " + {registers} + 32], rax\n",
        )
    };
}

#[unsafe(naked)]
pub(crate) unsafe extern "win64" fn capture(context: *mut Context) {
    naked_asm!(
        capture!("rcx", "rsp"),
        "mov rax, [rcx + {registers}]",
        "ret",
        registers = const REGISTERS_AT,
        floating = const FLOATING_AT,
        control = const offset_of!(Context, floating_control),
        segments = const offset_of!(Context, segments),
        flags = const offset_of!(Context, flags),
        processor_flags = const offset_of!(Context, processor_flags),
        rip = const offset_of!(Context, rip),
        whole = const WHOLE_CONTEXT,
    )
}

const ROOM: usize = size_of::<Context>() + 0x38;
const CONTEXT_AT: usize = 0x30;

macro_rules! with_context_of_caller {
    ($(#[$attribute:meta])* $name:ident, $($prepare:literal,)* => $to:ident) => {
        #[unsafe(naked)]
        pub(crate) unsafe extern "win64" fn $name() -> ! {
            naked_asm!(
                "sub rsp, {room}",
                capture!("rsp + {at}", "rsp + {room}"),
                $($prepare,)*
                "lea rcx, [rsp + {at}]",
                "call {to}",
                "ud2",
                to = sym $to,
                room = const ROOM,
                at = const CONTEXT_AT,
                registers = const REGISTERS_AT,
                floating = const FLOATING_AT,
                control = const offset_of!(Context, floating_control),
                segments = const offset_of!(Context, segments),
                flags = const offset_of!(Context, flags),
                processor_flags = const offset_of!(Context, processor_flags),
                rip = const offset_of!(Context, rip),
                whole = const WHOLE_CONTEXT,
            )
        }
    };
}

with_context_of_caller!(raise_status, "mov r8d, ecx", "xor edx, edx", => raise_from);
with_context_of_caller!(raise_record, "mov rdx, rcx", "xor r8d, r8d", => raise_from);
with_context_of_caller!(
    unwind_to,
    "mov [rsp + 32], r9",
    "mov r9, r8",
    "mov r8, rdx",
    "mov rdx, rcx",
    => unwind_from
);

#[repr(C)]
struct Return {
    rip: u64,
    cs: u64,
    flags: u64,
    rsp: u64,
    ss: u64,
}

pub(crate) unsafe fn restore(context: *const Context) -> ! {
    unsafe {
        let from = &*context;
        Crossing::leave_below(from.registers[STACK]);
        let place = Return {
            rip: from.rip,
            cs: selector::KERNEL_CODE.into(),
            flags: from.processor_flags.into(),
            rsp: from.registers[STACK],
            ss: selector::KERNEL_DATA.into(),
        };
        asm!(
            "cli",
            "mov rsp, {place}",
            "fxrstor64 [rcx + {floating}]",
            "mov rdx, [rcx + {registers} + 16]",
            "mov rbx, [rcx + {registers} + 24]",
            "mov rbp, [rcx + {registers} + 40]",
            "mov rsi, [rcx + {registers} + 48]",
            "mov rdi, [rcx + {registers} + 56]",
            "mov r8, [rcx + {registers} + 64]",
            "mov r9, [rcx + {registers} + 72]",
            "mov r10, [rcx + {registers} + 80]",
            "mov r11, [rcx + {registers} + 88]",
            "mov r12, [rcx + {registers} + 96]",
            "mov r13, [rcx + {registers} + 104]",
            "mov r14, [rcx + {registers} + 112]",
            "mov r15, [rcx + {registers} + 120]",
            "mov rax, [rcx + {registers}]",
            "mov rcx, [rcx + {registers} + 8]",
            "iretq",
            place = in(reg) &raw const place,
            in("rcx") context,
            floating = const FLOATING_AT,
            registers = const REGISTERS_AT,
            options(noreturn),
        );
    }
}

pub(crate) unsafe fn raise(status: u32) -> ! {
    let raise: unsafe extern "win64" fn(u32) -> ! = unsafe { transmute(raise_status as *const ()) };
    unsafe { raise(status) }
}

unsafe extern "C" {
    static copy_begins: u8;
    static copy_ends: u8;
    static copy_failed: u8;
}

global_asm!(
    ".globl copy_with_care, copy_begins, copy_ends, copy_failed",
    "copy_with_care:",
    "mov rcx, rdx",
    "copy_begins:",
    "rep movsb",
    "copy_ends:",
    "mov eax, 1",
    "ret",
    "copy_failed:",
    "xor eax, eax",
    "ret",
);

unsafe extern "C" {
    fn copy_with_care(to: *mut u8, from: *const u8, len: usize) -> u32;
}

pub(crate) unsafe fn copy_safely(to: *mut u8, from: *const u8, len: usize) -> bool {
    unsafe { copy_with_care(to, from, len) != 0 }
}

pub(crate) fn landing(at: u64) -> Option<u64> {
    let start = &raw const copy_begins as u64;
    let end = &raw const copy_ends as u64;
    (start..end)
        .contains(&at)
        .then_some(&raw const copy_failed as u64)
}

pub(crate) unsafe extern "win64" fn look_up_function(
    address: u64,
    image: *mut u64,
    _history: *mut u8,
) -> *const Function {
    let Some(module) = module::containing(address) else {
        unsafe { image.write(0) };
        return ptr::null();
    };
    unsafe { image.write(module.base) };
    module.function(address).map_or(ptr::null(), ptr::from_ref)
}

pub(crate) unsafe extern "win64" fn unwind_one(
    kind: u32,
    image: u64,
    _address: u64,
    function: *const Function,
    context: *mut Context,
    data: *mut u64,
    frame: *mut u64,
    _pointers: *mut u8,
) -> u64 {
    const UNWINDS: u32 = 2;
    let wanted = if kind & UNWINDS != 0 {
        Wanted::ForUnwinding
    } else {
        Wanted::ForExceptions
    };
    unsafe {
        let Ok(left) = leave(&Own::new(), image, &*function, wanted, &mut *context);
        frame.write(left.frame);
        match left.handler.filter(|_| kind != 0) {
            Some(handler) => {
                data.write(handler.data);
                handler.address
            }
            None => 0,
        }
    }
}

pub(crate) unsafe extern "win64" fn image_at(address: u64, base: *mut u64) -> u64 {
    let found = module::base_at(address);
    unsafe { base.write(found) };
    found
}

fn is_on_stack(address: u64) -> bool {
    let (low, high) = unsafe { Thread::stack(Thread::current()) };
    low != 0 && (low..high - 8).contains(&address)
}

unsafe fn walk(context: &Context, skipped: u32, to: *mut u64, room: u32) -> u32 {
    let mut at = *context;
    let mut count = 0;
    let mut seen = 0;
    let mut next = module::containing(at.rip);
    while count < room
        && is_on_stack(at.registers[STACK])
        && let Some(module) = next
    {
        unsafe { step(&module, &mut at, Wanted::ForExceptions) };
        next = module::containing(at.rip);
        if next.is_none() {
            break;
        }
        seen += 1;
        if seen > skipped {
            unsafe { to.add(count as usize).write(at.rip) };
            count += 1;
        }
    }
    count
}

unsafe extern "win64" fn walk_from(context: *const Context, given: *const u64) -> u32 {
    const OF_PROGRAM: u64 = 1;
    unsafe {
        let [to, room, flags] = given.cast::<[u64; 3]>().read();
        if flags & OF_PROGRAM != 0 {
            return 0;
        }
        walk(&*context, (flags >> 8) as u32, to as *mut u64, room as u32)
    }
}

unsafe extern "win64" fn capture_from(context: *const Context, given: *const u64) -> u32 {
    unsafe {
        let [skipped, room, to, hash] = given.cast::<[u64; 4]>().read();
        let to = to as *mut u64;
        let count = walk(&*context, skipped as u32, to, room as u32);
        if let Some(hash) = (hash as *mut u32).as_mut() {
            let sum = |sum: u32, index: u32| sum.wrapping_add(to.add(index as usize).read() as u32);
            *hash = (0..count).fold(0, sum);
        }
        count & 0xffff
    }
}

macro_rules! walkers {
    ($($name:ident => $to:ident;)*) => {
        $(#[unsafe(naked)]
        pub(crate) unsafe extern "win64" fn $name() -> u32 {
            naked_asm!(
                "mov [rsp + 8], rcx",
                "mov [rsp + 16], rdx",
                "mov [rsp + 24], r8",
                "mov [rsp + 32], r9",
                "sub rsp, {room}",
                "lea rcx, [rsp + 32]",
                "call {capture}",
                "lea rcx, [rsp + 32]",
                "lea rdx, [rsp + {given}]",
                "lea rax, [rsp + {given}]",
                "mov [rcx + {stack}], rax",
                "mov rax, [rsp + {back}]",
                "mov [rcx + {rip}], rax",
                "call {to}",
                "add rsp, {room}",
                "ret",
                capture = sym capture,
                to = sym $to,
                room = const WALK_ROOM,
                given = const WALK_ROOM + 8,
                back = const WALK_ROOM,
                stack = const offset_of!(Context, registers) + STACK * 8,
                rip = const offset_of!(Context, rip),
            )
        })*
    };
}

const WALK_ROOM: usize = 32 + size_of::<Context>() + 8;
const _: () = assert!(WALK_ROOM % 16 == 8);

walkers! {
    walk_frames => walk_from;
    capture_frames => capture_from;
}
