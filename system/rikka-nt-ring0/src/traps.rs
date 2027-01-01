use core::arch::{asm, global_asm};
use core::cell::UnsafeCell;
use core::mem::offset_of;
use core::mem::size_of;

use rikka_nt_executive::unwind::Context;
use rikka_nt_ring0_abi::{ORDER_VECTOR, selector};

use crate::exception::{self, Record};
use crate::level::DISPATCH;
use crate::panic::stop;
use crate::segments::TablePointer;
use crate::status::ACCESS_VIOLATION;
use crate::{
    apic, asynchronous, broadcast, cpu, dispatcher, exports, leaf, level, log, module, orders,
    processor, space, user,
};

const VECTORS: usize = 256;
const ENTRY_LEN: u64 = 16;
const INTERRUPT_GATE: u16 = 0x8e00;

const NON_MASKABLE: usize = 2;
const DOUBLE_FAULT: usize = 8;
const MACHINE_CHECK: usize = 18;

const FIRST_INTERRUPT: u64 = 0x20;
const GENERAL_PROTECTION: u64 = 13;
const PAGE_FAULT: u64 = 14;
const FAST_FAIL: u64 = 0x29;
const COUNTER_REGISTER: usize = 13;
const KERNEL_SECURITY_CHECK_FAILURE: u64 = 0x139;
const HIGHEST_USER_ADDRESS: u64 = 0x7fff_fffe_ffff;
const RED_ZONE_LEN: usize = 128;
const WRITES: u64 = 1 << 1;
const EXECUTES: u64 = 1 << 4;

const UNEXPECTED_KERNEL_MODE_TRAP: u64 = 0x7f;

#[repr(C, align(16))]
struct Frame {
    floating: [u64; 64],
    registers: [u64; 15],
    vector: u64,
    error: u64,
    rip: u64,
    cs: u64,
    flags: u64,
    rsp: u64,
    ss: u64,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Gate {
    low: u16,
    selector: u16,
    kind: u16,
    middle: u16,
    high: u32,
    reserved: u32,
}

impl Gate {
    const NONE: Self = Self {
        low: 0,
        selector: 0,
        kind: 0,
        middle: 0,
        high: 0,
        reserved: 0,
    };

    fn new(entry: u64, stack: u16) -> Self {
        Self {
            low: entry as u16,
            selector: selector::KERNEL_CODE,
            kind: INTERRUPT_GATE | stack,
            middle: (entry >> 16) as u16,
            high: (entry >> 32) as u32,
            reserved: 0,
        }
    }
}

struct Gates(UnsafeCell<[Gate; VECTORS]>);

unsafe impl Sync for Gates {}

static GATES: Gates = Gates(UnsafeCell::new([Gate::NONE; VECTORS]));

fn stack_of(vector: usize) -> u16 {
    match vector {
        DOUBLE_FAULT => 2,
        NON_MASKABLE => 3,
        MACHINE_CHECK => 4,
        _ => 1,
    }
}

pub(crate) fn load() -> u64 {
    let first = trap_entries as *const () as u64;
    let gates = unsafe { &mut *GATES.0.get() };
    for (vector, gate) in gates.iter_mut().enumerate() {
        *gate = Gate::new(first + vector as u64 * ENTRY_LEN, stack_of(vector));
    }
    let pointer = TablePointer {
        limit: size_of::<[Gate; VECTORS]>() as u16 - 1,
        base: gates.as_ptr() as u64,
    };
    unsafe { asm!("lidt [{}]", in(reg) &raw const pointer, options(nostack)) };
    gates.as_ptr() as u64
}

fn on_interrupt(vector: u8) {
    if vector == apic::SPURIOUS {
        return;
    }
    let before = level::raise(vector >> 4);
    if vector == apic::ASYNCHRONOUS {
        apic::finish();
        unsafe {
            asynchronous::on_interrupt();
            level::lower(before);
        }
        return;
    }
    if vector == apic::DISPATCH {
        apic::finish();
        unsafe {
            cpu::enable_interrupts();
            dispatcher::on_dispatch();
            cpu::disable_interrupts();
            level::lower(before);
        }
        return;
    }
    unsafe { cpu::enable_interrupts() };
    match vector {
        apic::BROADCAST => broadcast::on_interrupt(),
        apic::FORGET_PAGES => space::forget_as_asked(),
        apic::CLOCK => processor::on_clock(),
        ORDER_VECTOR => orders::on_arrival(),
        _ => log!("interrupt {vector:#x} of nobody"),
    }
    unsafe {
        cpu::disable_interrupts();
        apic::finish();
        level::lower(before);
    }
}

fn record_of(frame: &Frame, address: u64) -> Option<Record> {
    const DIVISION_BY_ZERO: u32 = 0xc000_0094;
    const SINGLE_STEP: u32 = 0x8000_0004;
    const BREAKPOINT: u32 = 0x8000_0003;
    const INTEGER_OVERFLOW: u32 = 0xc000_0095;
    const ILLEGAL_INSTRUCTION: u32 = 0xc000_001d;
    const FLOATING_ERROR: u32 = 0xc000_0090;
    let at = frame.rip;
    if level::current() >= DISPATCH && frame.vector == PAGE_FAULT {
        return None;
    }
    Some(match frame.vector {
        0 => Record::new(DIVISION_BY_ZERO, at, &[]),
        1 => Record::new(SINGLE_STEP, at, &[]),
        3 => Record::new(BREAKPOINT, at - 1, &[0]),
        4 => Record::new(INTEGER_OVERFLOW, at, &[]),
        6 => Record::new(ILLEGAL_INSTRUCTION, at, &[]),
        GENERAL_PROTECTION => Record::new(ACCESS_VIOLATION, at, &[0, u64::MAX]),
        PAGE_FAULT if address <= HIGHEST_USER_ADDRESS => {
            let kind = match frame.error {
                error if error & EXECUTES != 0 => 8,
                error if error & WRITES != 0 => 1,
                _ => 0,
            };
            Record::new(ACCESS_VIOLATION, at, &[kind, address])
        }
        16 | 19 => Record::new(FLOATING_ERROR, at, &[]),
        _ => return None,
    })
}

unsafe fn raise(frame: &Frame, mut record: Record) {
    let mut context = Context::EMPTY;
    let [
        r15,
        r14,
        r13,
        r12,
        r11,
        r10,
        r9,
        r8,
        rdi,
        rsi,
        rbp,
        rbx,
        rdx,
        rcx,
        rax,
    ] = frame.registers;
    context.registers = [
        rax, rcx, rdx, rbx, frame.rsp, rbp, rsi, rdi, r8, r9, r10, r11, r12, r13, r14, r15,
    ];
    context.rip = frame.rip;
    context.processor_flags = frame.flags as u32;
    context.segments[0] = frame.cs as u16;
    context.segments[5] = frame.ss as u16;
    context.floating = frame.floating;
    context.floating_control = (frame.floating[3]) as u32;
    unsafe { leaf::leave(&mut context) };
    if module::containing(context.rip).is_none() {
        return;
    }
    unsafe {
        cpu::enable_interrupts();
        exception::dispatch(&mut record, &mut context);
    }
}

fn is_of_program(frame: &Frame, address: u64) -> bool {
    const INTERRUPTS_ENABLED: u64 = 1 << 9;
    frame.vector == PAGE_FAULT
        && address <= HIGHEST_USER_ADDRESS
        && frame.error & EXECUTES == 0
        && frame.flags & INTERRUPTS_ENABLED != 0
        && level::current() < DISPATCH
}

unsafe extern "C" fn on_trap(frame: &mut Frame) {
    if frame.vector == NON_MASKABLE as u64 {
        return exports::on_unmaskable();
    }
    if frame.vector == FAST_FAIL {
        let code = frame.registers[COUNTER_REGISTER];
        stop(
            KERNEL_SECURITY_CHECK_FAILURE,
            [code, frame.rip, frame.rsp, 0],
        );
    }
    if frame.vector >= FIRST_INTERRUPT || frame.vector == apic::ASYNCHRONOUS.into() {
        return unsafe { exception::apart(|| on_interrupt(frame.vector as u8)) };
    }
    let address = cpu::fault_address();
    if is_of_program(frame, address) {
        let is_there = unsafe {
            cpu::enable_interrupts();
            let is_there = user::on_fault(address, frame.error & WRITES != 0);
            cpu::disable_interrupts();
            is_there
        };
        if is_there {
            return;
        }
    }
    if let Some(landing) = exception::landing(frame.rip) {
        frame.rip = landing;
        return;
    }
    if let Some(record) = record_of(frame, address) {
        unsafe { raise(frame, record) };
    }
    let mut above = [0_u64; 4];
    let stack = frame.rsp as *const u8;
    unsafe {
        exception::copy_safely(above.as_mut_ptr().cast(), stack, size_of_val(&above));
    }
    log!(
        "trap {} on processor {} with error {:#x} at {:#x}, address {:#x}, stack {:#x} {above:x?}",
        frame.vector,
        processor::number(),
        frame.error,
        frame.rip,
        address,
        frame.rsp
    );
    stop(
        UNEXPECTED_KERNEL_MODE_TRAP,
        [frame.vector, frame.error, frame.rip, address],
    );
}

unsafe extern "C" {
    fn trap_entries();
}

global_asm!(
    ".balign 16",
    ".globl trap_entries",
    "trap_entries:",
    ".set vector, 0",
    ".rept 256",
    ".balign 16",
    ".if (vector == 8) || ((vector >= 10) && (vector <= 14)) || (vector == 17) || (vector == 21) || (vector == 29) || (vector == 30)",
    ".else",
    "push 0",
    ".endif",
    ".byte 0x68",
    ".long vector",
    "jmp trap_common",
    ".set vector, vector + 1",
    ".endr",
    "trap_common:",
    "push rax",
    "push rcx",
    "push rdx",
    "push rbx",
    "push rbp",
    "push rsi",
    "push rdi",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "sub rsp, 512",
    "fxsave64 [rsp]",
    "cld",
    "mov rax, [rsp + {vector}]",
    "cmp rax, 2",
    "je 2f",
    "cmp rax, 8",
    "je 2f",
    "cmp rax, 18",
    "je 2f",
    "mov rsi, rsp",
    "mov rdi, [rsp + {stack}]",
    "sub rdi, {below}",
    "and rdi, -16",
    "mov rbx, rdi",
    "mov ecx, {words}",
    "rep movsq",
    "mov rsp, rbx",
    "2:",
    "mov rdi, rsp",
    "call {on_trap}",
    "fxrstor64 [rsp]",
    "add rsp, 512",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rdi",
    "pop rsi",
    "pop rbp",
    "pop rbx",
    "pop rdx",
    "pop rcx",
    "pop rax",
    "add rsp, 16",
    "iretq",
    on_trap = sym on_trap,
    vector = const offset_of!(Frame, vector),
    stack = const offset_of!(Frame, rsp),
    below = const size_of::<Frame>() + RED_ZONE_LEN,
    words = const size_of::<Frame>() / 8,
);
