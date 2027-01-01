use std::collections::HashSet;
use std::fs;

use anyhow::{Result, bail};
use rikka_nt_abi::entry::{self, frame};
use rikka_nt_abi::layout::teb;
use rikka_nt_executive::unwind::{self, Context, STACK, Wanted, find_function};
use rikka_nt_image::Machine;

use crate::home::Home;
use crate::modules::Modules;
use crate::target::{Held, Target};

const FRAME_REGISTER: usize = 5;
const LASTING: [usize; 8] = [3, FRAME_REGISTER, 6, 7, 12, 13, 14, 15];
const ARGUMENTS: [usize; 4] = [10, 2, 8, 9];

pub(crate) fn print(home: &Home, program: Option<&str>, depth: usize) -> Result<()> {
    let processes = home.processes()?;
    let is_wanted = |name: &str| {
        program.is_none_or(|wanted| {
            let name = name.to_ascii_lowercase();
            name.contains(&wanted.to_ascii_lowercase())
        })
    };
    if !processes.iter().any(|(_, name)| is_wanted(name)) {
        let names: Vec<_> = processes.iter().map(|(_, name)| name.as_str()).collect();
        bail!(
            "no program is called so; programs name themselves after their first thread, and \
             these run: {}",
            names.join(", ")
        );
    }
    for (process, name) in processes.iter().filter(|(_, name)| is_wanted(name)) {
        println!("===== {name} {process}");
        print_process(*process, depth)?;
    }
    Ok(())
}

fn print_process(process: i32, depth: usize) -> Result<()> {
    let mut threads = Vec::new();
    for entry in fs::read_dir(format!("/proc/{process}/task"))?.flatten() {
        let Some(id) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse().ok())
        else {
            continue;
        };
        if let Ok(held) = Held::hold(id) {
            threads.push((id, held));
        }
    }
    threads.sort_by_key(|(id, _)| *id);
    let target = Target::open(process)?;
    let modules = Modules::of(&target);
    let mut environments = HashSet::new();
    for (id, held) in &threads {
        let registers = held.registers()?;
        let environment = registers.gs_base;
        let is_environment =
            environment != 0 && target.word(environment + teb::SELF as u64) == Some(environment);
        if !is_environment || !environments.insert(environment) {
            continue;
        }
        println!("--- thread {id}");
        let walk = Walk {
            target: &target,
            modules: &modules,
            environment,
            depth,
        };
        walk.print(&registers);
    }
    Ok(())
}

struct Walk<'a> {
    target: &'a Target,
    modules: &'a Modules<'a>,
    environment: u64,
    depth: usize,
}

fn context_of(registers: &libc::user_regs_struct) -> Context {
    let mut context = Context::EMPTY;
    context.rip = registers.rip;
    context.registers = [
        registers.rax,
        registers.rcx,
        registers.rdx,
        registers.rbx,
        registers.rsp,
        registers.rbp,
        registers.rsi,
        registers.rdi,
        registers.r8,
        registers.r9,
        registers.r10,
        registers.r11,
        registers.r12,
        registers.r13,
        registers.r14,
        registers.r15,
    ];
    context
}

impl Walk<'_> {
    fn print(&self, registers: &libc::user_regs_struct) {
        let mut context = context_of(registers);
        let is_in_program = self.modules.find(context.rip).is_some();
        if !is_in_program {
            let host = self.target.mapping(context.rip);
            match host.filter(|host| !host.file.is_empty()) {
                Some(host) => {
                    println!("  host {}+{:#x}", host.file, context.rip - host.range.start)
                }
                None => println!("  host {:#x}", context.rip),
            }
            match self.entered(registers) {
                Some(entered) => context = entered,
                None => return println!("  no program runs"),
            }
        }
        self.follow(context);
    }

    fn entered(&self, registers: &libc::user_regs_struct) -> Option<Context> {
        let block = self.environment - entry::BLOCK_BEFORE_ENVIRONMENT as u64;
        let at = self.target.word(block + entry::FRAME as u64)?;
        let word = |offset: usize| self.target.word(at + offset as u64);
        let mut context = context_of(registers);
        for (register, offset) in LASTING.into_iter().zip((frame::LASTING..).step_by(8)) {
            context.registers[register] = word(offset)?;
        }
        for (register, offset) in ARGUMENTS.into_iter().zip((frame::ARGUMENTS..).step_by(8)) {
            context.registers[register] = word(offset)?;
        }
        context.registers[STACK] = word(frame::RSP)?;
        context.rip = word(frame::RIP)?;
        self.modules.find(context.rip);
        let number = word(frame::NUMBER)? as u32;
        let arguments = ARGUMENTS.map(|register| format!("{:#x}", context.registers[register]));
        let name = self.modules.call(number);
        let name = name.unwrap_or_else(|| format!("system call {number:#x}"));
        println!("  in {name}({}, …)", arguments.join(", "));
        Some(context)
    }

    fn follow(&self, mut context: Context) {
        let end = self.target.word(self.environment + teb::STACK_BASE as u64);
        let end = end.unwrap_or_default();
        for _ in 0..self.depth {
            let module = self.modules.find(context.rip);
            match &module {
                Some(module) => println!("  {}", module.describe(context.rip)),
                None => println!("  {:#x}", context.rip),
            }
            if context.rip <= u64::from(u32::MAX) {
                return self.follow_narrow(&context);
            }
            let stack = context.registers[STACK];
            if stack >= end {
                return;
            }
            let has_left = match module {
                Some(module) if module.machine == Machine::X64 => {
                    let base = module.range.start;
                    let within = (context.rip - base) as u32;
                    let left = match find_function(module.functions(), within) {
                        Some(function) => {
                            let wanted = Wanted::ForUnwinding;
                            unwind::leave(self.target, base, function, wanted, &mut context)
                                .map(|_| ())
                        }
                        None => unwind::leave_leaf(self.target, &mut context),
                    };
                    if let Err(error) = left {
                        return println!("  its stack cannot be read: {error}");
                    }
                    true
                }
                _ => self.leave_by_frame(&mut context),
            };
            if !has_left || context.rip == 0 || context.registers[STACK] <= stack {
                return;
            }
        }
    }

    fn leave_by_frame(&self, context: &mut Context) -> bool {
        let frame = context.registers[FRAME_REGISTER];
        let (Some(before), Some(caller)) = (self.target.word(frame), self.target.word(frame + 8))
        else {
            return false;
        };
        context.registers[FRAME_REGISTER] = before;
        context.registers[STACK] = frame + 16;
        context.rip = caller;
        true
    }

    fn follow_narrow(&self, context: &Context) {
        let mut frame = context.registers[FRAME_REGISTER] & u64::from(u32::MAX);
        for _ in 0..self.depth {
            let caller = self.target.narrow_word(frame + 4);
            let before = self.target.narrow_word(frame);
            let (Some(caller), Some(before)) = (caller, before) else {
                return;
            };
            match self.modules.find(caller) {
                Some(module) => println!("  {}", module.describe(caller)),
                None => println!("  {caller:#x}"),
            }
            if before <= frame {
                return;
            }
            frame = before;
        }
    }
}
