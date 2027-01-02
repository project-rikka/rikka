#![no_std]
#![no_main]
#![cfg_attr(panic = "unwind", feature(lang_items))]
#![cfg_attr(panic = "unwind", allow(internal_features))]

mod apic;
mod asynchronous;
mod attributes;
mod broadcast;
mod client;
mod cpu;
mod debugger;
mod deferred;
mod dispatcher;
mod driver;
mod exception;
mod exports;
mod foreign;
mod gate;
mod image;
mod io;
mod keys;
mod leaf;
mod level;
mod list;
mod log;
mod machine;
mod mdl;
mod memory;
mod module;
mod nls;
mod object;
mod orders;
mod panic;
mod plug;
mod process;
mod processor;
mod segments;
mod sockets;
mod space;
mod status;
mod text;
mod thread;
mod time;
mod trace;
mod traps;
mod unloaded;
mod user;

use core::hint::spin_loop;
use core::sync::atomic::{AtomicBool, Ordering};

use rikka_nt_ring0_abi::{Boot, Call};

static HAS_MEMORY: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
unsafe extern "C" fn _start(boot: &'static Boot, number: u32) -> ! {
    let is_first = number == 0;
    if is_first {
        machine::meet(boot);
        time::begin(boot);
        space::begin(boot);
        dispatcher::begin();
        HAS_MEMORY.store(true, Ordering::Release);
    }
    while !HAS_MEMORY.load(Ordering::Acquire) {
        spin_loop();
    }
    processor::begin(number);
    apic::enable();
    processor::join();
    unsafe { cpu::enable_interrupts() };
    if is_first {
        while u64::from(processor::online()) < boot.processor_count {
            spin_loop();
        }
        log!(
            "ring 0 runs with {} MiB and {} processors",
            boot.memory_len >> 20,
            boot.processor_count
        );
        module::begin();
        object::begin();
        foreign::begin();
        process::begin();
        processor::note_count(boot.processor_count as u8);
        thread::begin_burial();
        exports::set_release(&boot.release);
        debugger::begin();
        exports::begin_workers();
        orders::begin(boot);
        machine::ask(Call::Ready, [0; 6]);
    }
    machine::rest()
}
