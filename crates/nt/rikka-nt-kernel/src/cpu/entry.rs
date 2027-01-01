use std::arch::naked_asm;
use std::mem::offset_of;
use std::ops::Range;
use std::sync::atomic::{AtomicPtr, Ordering};

use rikka_nt_abi::{Context, NtStatus};

use super::block::{BLOCK_LEN, KERNEL, ThreadBlock, USER};

pub(crate) const SERVICE_COUNT: usize = 0x4000;
const _: () = assert!(SERVICE_COUNT.is_power_of_two());
const SHADOW_SPACE: u64 = 0x20;

/// The registers user mode entered the kernel with.
#[derive(Debug)]
#[repr(C, align(16))]
pub struct Frame {
    pub(crate) number: u64,
    pub(super) rbx: u64,
    rbp: u64,
    rsi: u64,
    rdi: u64,
    r12: u64,
    r13: u64,
    r14: u64,
    r15: u64,
    pub(crate) rsp: u64,
    pub(crate) rip: u64,
    registers: [u64; 4],
    pub(super) mxcsr: u32,
    pub(super) way: Way,
    xmm: [[u64; 2]; 10],
    eflags: u64,
}

/// How user mode asked for a system call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum Way {
    Stub,
    NarrowStub,
    Written,
    Instruction,
}

pub(crate) type RawEntry = unsafe extern "sysv64" fn(&mut Frame) -> u64;

/// The code that answers one system call.
#[derive(Clone, Copy, Debug)]
pub struct Entry(pub(crate) RawEntry);

pub(super) mod services {
    use super::{AtomicPtr, SERVICE_COUNT, unregistered};

    pub(in crate::cpu) static TABLE: [AtomicPtr<()>; SERVICE_COUNT] =
        [const { AtomicPtr::new(unregistered as *mut ()) }; SERVICE_COUNT];
}

pub(crate) fn register(number: u32, entry: RawEntry) {
    services::TABLE[number as usize].store(entry as *mut (), Ordering::Relaxed);
}

pub(crate) fn entry_address() -> u64 {
    system_call_entry as *const () as u64
}

unsafe extern "sysv64" fn unregistered(frame: &mut Frame) -> u64 {
    tracing::warn!(
        number = format_args!("{:#x}", frame.number),
        "unknown system call"
    );
    NtStatus::INVALID_SYSTEM_SERVICE.0.into()
}

pub(crate) fn current_frame() -> Option<&'static Frame> {
    let frame: *const Frame;
    unsafe {
        std::arch::asm!(
            "mov {}, gs:[{}]",
            out(reg) frame,
            const block_field(offset_of!(ThreadBlock, frame)),
            options(nostack, readonly, preserves_flags),
        );
        frame.as_ref()
    }
}

const _: () = {
    use rikka_nt_abi::entry::{BLOCK_BEFORE_ENVIRONMENT, FRAME, frame};
    assert!(offset_of!(Frame, xmm) % 16 == 0);
    assert!(offset_of!(Frame, number) == frame::NUMBER);
    assert!(offset_of!(Frame, rbx) == frame::LASTING);
    assert!(offset_of!(Frame, rsp) == frame::RSP);
    assert!(offset_of!(Frame, rip) == frame::RIP);
    assert!(offset_of!(Frame, registers) == frame::ARGUMENTS);
    assert!(offset_of!(ThreadBlock, frame) == FRAME);
    assert!(BLOCK_LEN == BLOCK_BEFORE_ENVIRONMENT);
};

impl Frame {
    const EMPTY: Self = Self {
        number: 0,
        rbx: 0,
        rbp: 0,
        rsi: 0,
        rdi: 0,
        r12: 0,
        r13: 0,
        r14: 0,
        r15: 0,
        rsp: 0,
        rip: 0,
        registers: [0; 4],
        mxcsr: 0,
        way: Way::Stub,
        xmm: [[0; 2]; 10],
        eflags: Context::INITIAL_EFLAGS as u64,
    };

    pub(crate) fn with_arguments(arguments: &[u64]) -> Self {
        let mut registers = [0; 4];
        let count = arguments.len().min(registers.len());
        registers[..count].copy_from_slice(&arguments[..count]);
        let rest = arguments[count..].as_ptr() as u64;
        Self {
            rsp: rest.wrapping_sub(SHADOW_SPACE),
            registers,
            ..Self::EMPTY
        }
    }

    pub(super) fn write_to(&self, context: &mut Context) {
        context.rbx = self.rbx;
        context.rbp = self.rbp;
        context.rsi = self.rsi;
        context.rdi = self.rdi;
        context.r12 = self.r12;
        context.r13 = self.r13;
        context.r14 = self.r14;
        context.r15 = self.r15;
        context.mxcsr = self.mxcsr;
        context.floating.mxcsr = self.mxcsr;
        context.floating.xmm[6..16].copy_from_slice(&self.xmm);
        if self.way == Way::Instruction {
            context.eflags = self.eflags as u32;
            context.rcx = self.rip;
            context.r10 = self.registers[0];
            context.r11 = self.eflags;
        }
    }

    pub(super) fn of_instruction(context: &Context) -> Self {
        let mut frame = Self {
            number: context.rax & (SERVICE_COUNT as u64 - 1),
            rbx: context.rbx,
            rbp: context.rbp,
            rsi: context.rsi,
            rdi: context.rdi,
            r12: context.r12,
            r13: context.r13,
            r14: context.r14,
            r15: context.r15,
            rsp: context.rsp,
            rip: context.rip,
            registers: [context.r10, context.rdx, context.r8, context.r9],
            mxcsr: context.mxcsr,
            way: Way::Instruction,
            eflags: context.eflags.into(),
            ..Self::EMPTY
        };
        frame.xmm.copy_from_slice(&context.floating.xmm[6..16]);
        frame
    }

    pub(super) fn written(number: u32, arguments: u64) -> Self {
        Self {
            number: number.into(),
            rsp: arguments,
            way: Way::Written,
            ..Self::EMPTY
        }
    }

    pub(super) fn is_by_instruction(&self) -> bool {
        self.way == Way::Instruction
    }

    pub(super) fn turn_into_instruction(&mut self, behind_stub: Option<u64>) {
        self.way = Way::Instruction;
        self.eflags = Context::INITIAL_EFLAGS.into();
        self.registers[0] = 0;
        if let Some(behind_stub) = behind_stub {
            self.rip = behind_stub;
            self.rsp -= size_of::<u64>() as u64;
        }
    }

    pub(super) fn redirect(&mut self, callback: u64) {
        self.registers[0] = std::mem::replace(&mut self.rip, callback);
    }

    pub(crate) fn is_compat(&self) -> bool {
        matches!(self.way, Way::NarrowStub | Way::Written)
    }

    pub(crate) fn drop_arguments(&mut self, count: usize) {
        if self.is_compat() {
            self.rsp += (count * size_of::<u32>()) as u64;
        }
    }

    pub(super) fn registers(&self) -> &[u64; 4] {
        &self.registers
    }

    fn behind_registers(&self) -> u64 {
        let return_address = match self.way {
            Way::Instruction => size_of::<u64>() as u64,
            _ => 0,
        };
        self.rsp + return_address + SHADOW_SPACE
    }

    pub(super) fn stack_arguments(&self) -> *const u64 {
        self.behind_registers() as *const u64
    }

    pub(crate) fn argument(&self, index: usize) -> Result<u64, NtStatus> {
        if self.way == Way::Written {
            return Ok(unsafe { (self.rsp as *const u64).add(index).read() });
        }
        if self.is_compat() {
            let at = super::User::<u32>::new(self.rsp).at(index);
            return at.read().map(u64::from);
        }
        match self.registers.get(index) {
            Some(&value) => Ok(value),
            None => {
                let at = super::User::<u64>::new(self.behind_registers());
                at.at(index - self.registers.len()).read()
            }
        }
    }
}

macro_rules! restore_lasting_registers {
    () => {
        concat!(
            "mov rbx, [rsp + {rbx}]\n",
            "mov rbp, [rsp + {rbx} + 0x08]\n",
            "mov rsi, [rsp + {rbx} + 0x10]\n",
            "mov rdi, [rsp + {rbx} + 0x18]\n",
            "mov r12, [rsp + {rbx} + 0x20]\n",
            "mov r13, [rsp + {rbx} + 0x28]\n",
            "mov r14, [rsp + {rbx} + 0x30]\n",
            "mov r15, [rsp + {rbx} + 0x38]\n",
            "movaps xmm6, [rsp + {xmm}]\n",
            "movaps xmm7, [rsp + {xmm} + 0x10]\n",
            "movaps xmm8, [rsp + {xmm} + 0x20]\n",
            "movaps xmm9, [rsp + {xmm} + 0x30]\n",
            "movaps xmm10, [rsp + {xmm} + 0x40]\n",
            "movaps xmm11, [rsp + {xmm} + 0x50]\n",
            "movaps xmm12, [rsp + {xmm} + 0x60]\n",
            "movaps xmm13, [rsp + {xmm} + 0x70]\n",
            "movaps xmm14, [rsp + {xmm} + 0x80]\n",
            "movaps xmm15, [rsp + {xmm} + 0x90]",
        )
    };
}

#[unsafe(naked)]
unsafe extern "C" fn system_call_entry() {
    naked_asm!(
        "mov r11, rsp",
        "mov rsp, gs:[{kernel_stack}]",
        "mov byte ptr gs:[{selector}], {kernel}",
        "sub rsp, {frame_len}",
        "and eax, {number_mask}",
        "mov [rsp + {number}], rax",
        "mov [rsp + {rbx}], rbx",
        "mov [rsp + {rbx} + 0x08], rbp",
        "mov [rsp + {rbx} + 0x10], rsi",
        "mov [rsp + {rbx} + 0x18], rdi",
        "mov [rsp + {rbx} + 0x20], r12",
        "mov [rsp + {rbx} + 0x28], r13",
        "mov [rsp + {rbx} + 0x30], r14",
        "mov [rsp + {rbx} + 0x38], r15",
        "mov [rsp + {registers}], r10",
        "mov [rsp + {registers} + 0x08], rdx",
        "mov [rsp + {registers} + 0x10], r8",
        "mov [rsp + {registers} + 0x18], r9",
        "mov rcx, [r11]",
        "add r11, 8",
        "mov [rsp + {rip}], rcx",
        "mov [rsp + {rsp}], r11",
        "mov dword ptr [rsp + {way}], {stub}",
        "stmxcsr [rsp + {mxcsr}]",
        "movaps [rsp + {xmm}], xmm6",
        "movaps [rsp + {xmm} + 0x10], xmm7",
        "movaps [rsp + {xmm} + 0x20], xmm8",
        "movaps [rsp + {xmm} + 0x30], xmm9",
        "movaps [rsp + {xmm} + 0x40], xmm10",
        "movaps [rsp + {xmm} + 0x50], xmm11",
        "movaps [rsp + {xmm} + 0x60], xmm12",
        "movaps [rsp + {xmm} + 0x70], xmm13",
        "movaps [rsp + {xmm} + 0x80], xmm14",
        "movaps [rsp + {xmm} + 0x90], xmm15",
        "mov gs:[{frame}], rsp",
        "cmp qword ptr gs:[{user_base}], 0",
        "jne 5f",
        "6:",
        "mov rdi, rsp",
        "lea r11, [rip + {services}]",
        "call [r11 + rax * 8]",
        "cmp qword ptr [rip + {callback}], 0",
        "jne 10f",
        "3:",
        restore_lasting_registers!(),
        "mov r11, gs:[{user_base}]",
        "test r11, r11",
        "jnz 7f",
        "8:",
        "mov byte ptr gs:[{selector}], {user}",
        ".globl rikka_nt_leaving",
        ".hidden rikka_nt_leaving",
        "rikka_nt_leaving:",
        "mov r11, gs:[{requests}]",
        "cmp dword ptr [r11], 0",
        "jne 4f",
        "mov r11, [rsp + {rsp}]",
        "lea rsp, [r11 - 8]",
        "ret",
        ".globl rikka_nt_left",
        ".hidden rikka_nt_left",
        "rikka_nt_left:",
        "4:",
        "mov byte ptr gs:[{selector}], {kernel}",
        "cmp qword ptr gs:[{user_base}], 0",
        "je 9f",
        "mov rcx, gs:[{kernel_base}]",
        "wrfsbase rcx",
        "9:",
        "mov rdi, rsp",
        "mov rsi, rax",
        "call {attend}",
        "jmp 3b",
        "5:",
        "mov rcx, gs:[{kernel_base}]",
        "wrfsbase rcx",
        "jmp 6b",
        "7:",
        "wrfsbase r11",
        "jmp 8b",
        "10:",
        "mov rdi, rsp",
        "mov rsi, rax",
        "call {leave_instrumented}",
        "jmp rikka_nt_leave_by_return",
        user_base = const block_field(offset_of!(ThreadBlock, user_base)),
        kernel_base = const block_field(offset_of!(ThreadBlock, kernel_base)),
        kernel_stack = const block_field(offset_of!(ThreadBlock, kernel_stack)),
        selector = const block_field(offset_of!(ThreadBlock, selector)),
        frame = const block_field(offset_of!(ThreadBlock, frame)),
        kernel = const KERNEL,
        user = const USER,
        frame_len = const size_of::<Frame>(),
        number = const offset_of!(Frame, number),
        rbx = const offset_of!(Frame, rbx),
        rsp = const offset_of!(Frame, rsp),
        rip = const offset_of!(Frame, rip),
        registers = const offset_of!(Frame, registers),
        mxcsr = const offset_of!(Frame, mxcsr),
        way = const offset_of!(Frame, way),
        xmm = const offset_of!(Frame, xmm),
        callback = sym super::instrumentation::CALLBACK,
        leave_instrumented = sym super::instrumentation::leave_instrumented,
        stub = const Way::Stub as u32,
        number_mask = const SERVICE_COUNT - 1,
        services = sym services::TABLE,
        requests = const block_field(offset_of!(ThreadBlock, requests)),
        attend = sym super::interrupt::attend,
    )
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn enter_by_instruction() {
    naked_asm!(
        "cmp qword ptr gs:[{user_base}], 0",
        "je 6f",
        "mov rcx, gs:[{kernel_base}]",
        "wrfsbase rcx",
        "6:",
        "mov rax, [rsp + {number}]",
        "mov rdi, rsp",
        "lea r11, [rip + {services}]",
        "call [r11 + rax * 8]",
        "mov qword ptr [rsp + {registers}], 0",
        "cmp qword ptr [rip + {callback}], 0",
        "je 3f",
        "mov rdi, rsp",
        "mov rsi, rax",
        "call {leave_instrumented}",
        ".globl rikka_nt_leave_by_return",
        ".hidden rikka_nt_leave_by_return",
        "rikka_nt_leave_by_return:",
        "3:",
        "test dword ptr [rsp + {eflags}], {trap_flag}",
        "jnz 5f",
        restore_lasting_registers!(),
        "mov r11, gs:[{user_base}]",
        "test r11, r11",
        "jz 8f",
        "wrfsbase r11",
        "8:",
        "mov byte ptr gs:[{selector}], {user}",
        ".globl rikka_nt_instruction_leaving",
        ".hidden rikka_nt_instruction_leaving",
        "rikka_nt_instruction_leaving:",
        "mov r11, gs:[{requests}]",
        "cmp dword ptr [r11], 0",
        "jne 4f",
        "mov rdx, [rsp + {rsp}]",
        "mov rcx, [rsp + {rip}]",
        "mov r11, [rsp + {eflags}]",
        "mov r10, [rsp + {registers}]",
        "push {data}",
        "push rdx",
        "push r11",
        "push {code}",
        "push rcx",
        "xor edx, edx",
        "xor r8d, r8d",
        "xor r9d, r9d",
        "iretq",
        ".globl rikka_nt_instruction_left",
        ".hidden rikka_nt_instruction_left",
        "rikka_nt_instruction_left:",
        "4:",
        "mov byte ptr gs:[{selector}], {kernel}",
        "cmp qword ptr gs:[{user_base}], 0",
        "je 9f",
        "mov rcx, gs:[{kernel_base}]",
        "wrfsbase rcx",
        "9:",
        "mov rdi, rsp",
        "mov rsi, rax",
        "call {attend}",
        "jmp 3b",
        "5:",
        "mov rdi, rsp",
        "mov rsi, rax",
        "call {leave_stepped}",
        user_base = const block_field(offset_of!(ThreadBlock, user_base)),
        kernel_base = const block_field(offset_of!(ThreadBlock, kernel_base)),
        selector = const block_field(offset_of!(ThreadBlock, selector)),
        requests = const block_field(offset_of!(ThreadBlock, requests)),
        kernel = const KERNEL,
        user = const USER,
        number = const offset_of!(Frame, number),
        rbx = const offset_of!(Frame, rbx),
        rsp = const offset_of!(Frame, rsp),
        rip = const offset_of!(Frame, rip),
        xmm = const offset_of!(Frame, xmm),
        eflags = const offset_of!(Frame, eflags),
        registers = const offset_of!(Frame, registers),
        callback = sym super::instrumentation::CALLBACK,
        leave_instrumented = sym super::instrumentation::leave_instrumented,
        trap_flag = const Context::TRAP_FLAG,
        data = const Context::DATA_SELECTOR,
        code = const Context::CODE_SELECTOR,
        services = sym services::TABLE,
        attend = sym super::interrupt::attend,
        leave_stepped = sym super::interrupt::leave_stepped,
    )
}

pub(super) fn ways_out() -> [(Range<u64>, u64); 2] {
    unsafe extern "C" {
        static rikka_nt_leaving: u8;
        static rikka_nt_left: u8;
        static rikka_nt_instruction_leaving: u8;
        static rikka_nt_instruction_left: u8;
    }
    [
        (&raw const rikka_nt_leaving, &raw const rikka_nt_left),
        (
            &raw const rikka_nt_instruction_leaving,
            &raw const rikka_nt_instruction_left,
        ),
    ]
    .map(|(leaving, left)| (leaving as u64..left as u64, left as u64))
}

pub(super) const fn block_field(offset: usize) -> i32 {
    offset as i32 - BLOCK_LEN as i32
}
