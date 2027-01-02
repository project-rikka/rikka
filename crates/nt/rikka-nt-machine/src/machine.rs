use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use kvm_bindings::{KVM_MAX_CPUID_ENTRIES, KVM_MEM_READONLY, kvm_msi, kvm_userspace_memory_region};
use kvm_ioctls::{Cap, Kvm, VcpuExit, VcpuFd, VmFd};
use rikka_nt_ring0_abi::{
    Boot, CALL_PORT, Call, Flat, KERNEL_BASE, MEMORY_BASE, Mailbox, ORDER_COUNT, ORDER_VECTOR,
    Order, OrderKind, PAGE_LEN, PageRights, Release, SHARED_PAGE, SYSTEM_CALL_WAITS, Service,
};

use crate::attached::Attached;
use crate::error::failed_to;
use crate::exchange::Exchange;
use crate::kernel::KernelImage;
use crate::orders::{Orders, Refusal};
use crate::paging::Tables;
use crate::processor::{self, Beginning};
use crate::{Error, Memory, Result};

const STACK_LEN: u64 = 0x1_0000;
const RETURN_ADDRESS_LEN: u64 = 8;
const ARGUMENTS_AT: u64 = 8;
const RESULT_AT: u64 = 56;
const MOST_MEMORY: u64 = 3 << 30;
const MOST_PROCESSORS: u8 = 64;
const EXCHANGE_LEN: u64 = 512 << 20;
const SHARED_PAGE_AT: u64 = 0xe000_0000;
const TASK_AT: usize = 0xfffb_d000;
const INTERRUPTS_AT: u32 = 0xfee0_0000;
const DESTINATION_SHIFT: u32 = 12;

/// Why a processor came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Ending {
    /// The kernel is ready.
    Ready,
    /// The kernel cannot go on: the code of the stop and its parameters.
    Stopped { code: u64, parameters: [u64; 4] },
}

/// The system around a machine, which the kernel turns to.
pub trait Host: Sync {
    /// Does something for the kernel, and gives a status when it refuses.
    ///
    /// # Errors
    ///
    /// Fails when it refuses.
    fn serve(
        &self,
        machine: &Machine,
        service: Service,
        arguments: [u64; 4],
    ) -> Result<u64, Refusal>;

    /// Does something for the kernel that takes a while. The end is told by
    /// [`OrderKind::Finish`] with the token.
    fn serve_later(&self, machine: &Machine, service: Service, arguments: [u64; 3], token: u64);

    /// Calls a function of the system, given by its index, the addresses of its
    /// arguments and of who waits, and the process and thread that call. Tells
    /// its status, or nothing when that follows.
    fn call(&self, machine: &Machine, given: [u64; 5]) -> Option<u32>;

    /// What was posted with a second argument is done.
    fn answered(&self, token: u64);

    /// Something a program asked is done.
    fn completed(&self, machine: &Machine, cookie: u64, status: u32, information: u64);
}

/// What a machine is told when it starts.
#[derive(Clone, Copy, Debug)]
pub struct Start {
    /// The time since the start of the system, in units of 100 ns.
    pub interrupt_time: u64,
    /// The time since 1601, in units of 100 ns.
    pub system_time: u64,
    pub release: Release,
    /// The address of the page Windows shares with everybody, which stays
    /// mapped as long as the machine runs.
    pub shared_page: u64,
}

/// How large a machine is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// The memory in bytes, of which not more than 3 GiB are used.
    pub memory: u64,
    /// The processors, from 1 to 64.
    pub processors: u8,
}

/// A machine with the kernel in its memory, which anybody may use while its
/// processors run.
pub struct Machine {
    vm: VmFd,
    memory: Memory,
    tables: Tables,
    mailboxes: u64,
    orders: Orders,
    exchange: Exchange,
    attached: Attached,
    exports: HashMap<String, u64>,
    loans: HashMap<String, u64>,
    kernel_len: u64,
}

/// A processor of a machine, to be run by a thread of its own.
pub struct Processor {
    processor: VcpuFd,
    number: u8,
    machine: Arc<Machine>,
}

impl fmt::Debug for Machine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Machine")
            .field("memory", &self.memory)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Processor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Processor")
            .field("number", &self.number)
            .finish_non_exhaustive()
    }
}

fn lay_out(memory: &mut Memory, image: &KernelImage) -> Result<Tables> {
    let tables = Tables::new(memory)?;
    let data = PageRights {
        writes: true,
        executes: false,
    };
    let len = memory.len();
    tables.map(memory, MEMORY_BASE, 0, len, data)?;
    let kernel_at = memory.take(image.bytes.len() as u64)?;
    memory.write(kernel_at, &image.bytes)?;
    for segment in &image.segments {
        let rights = PageRights {
            writes: segment.writes,
            executes: segment.executes,
        };
        let from = segment.range.start;
        let len = segment.range.end - from;
        tables.map(memory, KERNEL_BASE + from, kernel_at + from, len, rights)?;
    }
    Ok(tables)
}

impl Machine {
    /// Makes a machine that is about to start the kernel of a file on all its
    /// processors. Drivers also find in it what is lent to it under these names,
    /// which [`Machine::lend`] provides.
    ///
    /// # Errors
    ///
    /// Fails without access to KVM, and when the file is no kernel.
    pub fn new(
        kernel: &[u8],
        lent: &[String],
        size: Size,
        start: Start,
    ) -> Result<(Arc<Self>, Vec<Processor>)> {
        let version = start.release.file_version();
        let image = KernelImage::load(kernel, KERNEL_BASE, version, lent)?;
        let count = size.processors.clamp(1, MOST_PROCESSORS);
        let kvm = Kvm::new().map_err(failed_to("open KVM"))?;
        let vm = kvm.create_vm().map_err(failed_to("make a machine"))?;
        vm.set_tss_address(TASK_AT)
            .map_err(failed_to("make a machine"))?;
        vm.create_irq_chip()
            .map_err(failed_to("make an interrupt controller"))?;
        let mut memory = Memory::new(size.memory.min(MOST_MEMORY))?;
        let region = kvm_userspace_memory_region {
            slot: 0,
            flags: 0,
            guest_phys_addr: 0,
            memory_size: memory.len(),
            userspace_addr: memory.host_address(),
        };
        unsafe { vm.set_user_memory_region(region) }.map_err(failed_to("give memory"))?;

        let shared = kvm_userspace_memory_region {
            slot: 1,
            flags: KVM_MEM_READONLY,
            guest_phys_addr: SHARED_PAGE_AT,
            memory_size: PAGE_LEN,
            userspace_addr: start.shared_page,
        };
        unsafe { vm.set_user_memory_region(shared) }.map_err(failed_to("share a page"))?;

        let tables = lay_out(&mut memory, &image)?;
        for place in [SHARED_PAGE, start.shared_page] {
            tables.map(
                &mut memory,
                place,
                SHARED_PAGE_AT,
                PAGE_LEN,
                PageRights::READS,
            )?;
        }
        let stacks = memory.take(STACK_LEN * u64::from(count))?;
        let mailboxes = memory.take(size_of::<Mailbox>() as u64 * u64::from(count))?;
        let boot_at = memory.take(PAGE_LEN)?;
        let exchange = Exchange::new(&mut memory, EXCHANGE_LEN)?;
        let orders = memory.take((size_of::<Order>() * ORDER_COUNT) as u64)?;
        if !kvm.check_extension(Cap::TscDeadlineTimer) {
            return Err(Error::NoTimer);
        }
        let known = kvm
            .get_supported_cpuid(KVM_MAX_CPUID_ENTRIES)
            .map_err(failed_to("ask for processor features"))?;
        let start_of = |number: u8| Beginning {
            tables: tables.root(),
            entry: image.entry,
            stack: MEMORY_BASE + stacks + STACK_LEN * (u64::from(number) + 1) - RETURN_ADDRESS_LEN,
            boot: MEMORY_BASE + boot_at,
        };
        let made: Vec<_> = (0..count)
            .map(|number| processor::create(&vm, number, &known, &start_of(number)))
            .collect::<Result<_>>()?;
        let counter_rate = made[0]
            .get_tsc_khz()
            .map_err(failed_to("measure the counter"))?;
        let boot = Boot {
            memory_len: memory.len(),
            free_from: memory.free_from(),
            mailboxes,
            processor_count: count.into(),
            orders,
            counter_rate: counter_rate.into(),
            interrupt_time: start.interrupt_time,
            system_time: start.system_time,
            release: start.release,
        };
        memory.write(boot_at, boot.as_bytes())?;
        let machine = Arc::new(Self {
            vm,
            memory,
            tables,
            mailboxes,
            orders: Orders::new(orders),
            exchange,
            attached: Attached::new(),
            exports: image.exports,
            loans: image.loans,
            kernel_len: image.bytes.len() as u64,
        });
        let processors = (0..count)
            .zip(made)
            .map(|(number, processor)| Processor {
                processor,
                number,
                machine: machine.clone(),
            })
            .collect();
        Ok((machine, processors))
    }

    /// Interrupts a processor.
    ///
    /// # Errors
    ///
    /// Fails when KVM does not deliver it.
    pub fn interrupt(&self, processor: u8, vector: u8) -> Result<()> {
        let message = kvm_msi {
            address_lo: INTERRUPTS_AT | u32::from(processor) << DESTINATION_SHIFT,
            data: vector.into(),
            ..Default::default()
        };
        self.vm
            .signal_msi(message)
            .map(drop)
            .map_err(failed_to("interrupt a processor"))
    }

    fn parts(&self, address: u64, len: usize) -> Result<Vec<(u64, usize)>> {
        let mut parts = Vec::new();
        let mut done = 0;
        while done < len {
            let at = address + done as u64;
            let found = self.tables.find(&self.memory, at)?;
            let (physical, room) = found.ok_or(Error::Address(at))?;
            let part = (len - done).min(room as usize);
            parts.push((physical, part));
            done += part;
        }
        Ok(parts)
    }

    /// Copies bytes out of the address space of the kernel.
    ///
    /// # Errors
    ///
    /// Fails when they are not all in memory.
    pub fn read(&self, address: u64, len: usize) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(len);
        for (physical, len) in self.parts(address, len)? {
            let part = self.memory.read(physical, len);
            bytes.extend(part.ok_or(Error::Address(physical))?);
        }
        Ok(bytes)
    }

    /// Copies words out of the address space of the kernel.
    ///
    /// # Errors
    ///
    /// Fails when they are not all in memory.
    pub fn read_words<const COUNT: usize>(&self, address: u64) -> Result<[u64; COUNT]> {
        const LEN: usize = size_of::<u64>();
        let bytes = self.read(address, COUNT * LEN)?;
        let (words, _) = bytes.as_chunks::<LEN>();
        Ok(std::array::from_fn(|index| {
            u64::from_le_bytes(words[index])
        }))
    }

    /// Copies bytes into the address space of the kernel.
    ///
    /// # Errors
    ///
    /// Fails when they do not all fit into memory.
    pub fn write(&self, address: u64, bytes: &[u8]) -> Result<()> {
        let mut rest = bytes;
        for (physical, len) in self.parts(address, bytes.len())? {
            let (part, after) = rest.split_at(len);
            self.memory.write(physical, part)?;
            rest = after;
        }
        Ok(())
    }

    /// The memory of the machine, whose offsets are physical addresses.
    #[must_use]
    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    /// How long the kernel is in memory.
    #[must_use]
    pub fn kernel_len(&self) -> u64 {
        self.kernel_len
    }

    /// Lets the kernel reach memory of this process, which stays mapped until it
    /// is detached, and tells its physical address.
    ///
    /// # Errors
    ///
    /// Fails when it is too large or KVM does not take it.
    pub fn attach(&self, address: u64, len: u64) -> Result<u64> {
        self.attached.add(&self.vm, address, len)
    }

    /// Undoes this, and tells where the memory was and its length.
    ///
    /// # Errors
    ///
    /// Fails when nothing is attached there.
    pub fn detach(&self, physical: u64) -> Result<(u64, u64)> {
        self.attached.remove(&self.vm, physical)
    }

    /// The address of what the kernel has for drivers under a name.
    #[must_use]
    pub fn export(&self, name: &str) -> Option<u64> {
        self.exports.get(name).copied()
    }

    /// Provides what is lent to the kernel under a name: code that jumps to it,
    /// or its value.
    ///
    /// # Errors
    ///
    /// Fails when it is longer than the room for it.
    pub fn lend(&self, name: &str, bytes: &[u8]) -> Result<()> {
        if bytes.len() > KernelImage::LOAN_LEN {
            return Err(Error::Kernel("loan too long"));
        }
        let place = self.loans.get(name);
        place.map_or(Ok(()), |&place| self.write(place, bytes))
    }

    /// Has the kernel do something and waits until it is done.
    ///
    /// # Errors
    ///
    /// Fails when the machine ends before.
    pub fn order(&self, kind: OrderKind, arguments: [u64; 3]) -> Result<Result<u64, Refusal>> {
        let (number, order) = self.begin(kind, arguments, false)?;
        self.orders.wait(number, order)
    }

    /// Has the kernel do something without waiting for it.
    ///
    /// # Errors
    ///
    /// Fails when the machine has ended.
    pub fn post(&self, kind: OrderKind, arguments: [u64; 3]) -> Result<()> {
        self.begin(kind, arguments, true).map(drop)
    }

    fn place_of_order(&self, number: usize) -> Result<*mut Order> {
        self.memory.order(self.orders.address(), number)
    }

    fn begin(
        &self,
        kind: OrderKind,
        arguments: [u64; 3],
        is_posted: bool,
    ) -> Result<(usize, *mut Order)> {
        let place = |number| self.place_of_order(number);
        let begun = self.orders.begin(kind, arguments, is_posted, place)?;
        self.interrupt(0, ORDER_VECTOR)?;
        Ok(begun)
    }

    /// Takes memory for what is handed to the kernel, and tells its address
    /// there.
    ///
    /// # Errors
    ///
    /// Fails when not as much is left.
    pub fn take(&self, len: usize) -> Result<u64> {
        self.exchange.take(len)
    }

    /// Gives memory back that was taken.
    pub fn give_back(&self, address: u64) {
        self.exchange.give_back(address);
    }

    fn answer(&self, processor: u8, host: &dyn Host) -> Result<Option<Ending>> {
        let at = self.mailboxes + u64::from(processor) * size_of::<Mailbox>() as u64;
        let word = |index: u64| self.memory.read_word(at + index * 8);
        let [first, second, third, fourth, fifth] =
            [word(1)?, word(2)?, word(3)?, word(4)?, word(5)?];
        match Call::of(word(0)?) {
            Some(Call::Print) => {
                let text = self.memory.read(first, second as usize);
                let text = text.ok_or_else(|| Error::Processor("text outside".to_owned()))?;
                tracing::info!(target: "rikka_nt::ring0", "{}", String::from_utf8_lossy(&text));
                Ok(None)
            }
            Some(Call::Ready) => Ok(Some(Ending::Ready)),
            Some(Call::Answered) => {
                let number = first as usize % ORDER_COUNT;
                let was_posted = self.orders.note_done(number, self.place_of_order(number)?);
                if was_posted {
                    host.answered(second);
                }
                Ok(None)
            }
            Some(Call::Serve) => {
                let service = Service::of(first);
                let service =
                    service.ok_or_else(|| Error::Processor("unknown service".to_owned()))?;
                let served = host.serve(self, service, [second, third, fourth, fifth]);
                let (value, status) = match served {
                    Ok(value) => (value, 0),
                    Err(Refusal(status)) => (0, status),
                };
                self.memory.write_word(at + ARGUMENTS_AT, value)?;
                self.memory.write_word(at + RESULT_AT, status.into())?;
                Ok(None)
            }
            Some(Call::ServeLater) => {
                let service = Service::of(first);
                let service =
                    service.ok_or_else(|| Error::Processor("unknown service".to_owned()))?;
                host.serve_later(self, service, [second, third, fourth], fifth);
                Ok(None)
            }
            Some(Call::System) => {
                let status = host.call(self, [first, second, third, fourth, fifth]);
                let status = status.map_or(SYSTEM_CALL_WAITS, u64::from);
                self.memory.write_word(at + RESULT_AT, status)?;
                Ok(None)
            }
            Some(Call::Completed) => {
                host.completed(self, first, second as u32, third);
                Ok(None)
            }
            Some(Call::Stop) => Ok(Some(Ending::Stopped {
                code: first,
                parameters: [second, third, fourth, fifth],
            })),
            None => Err(Error::Processor("unknown call".to_owned())),
        }
    }
}

const NO_DEVICE: u8 = 0xff;

impl Processor {
    /// Runs the processor until the kernel has something to tell.
    ///
    /// # Errors
    ///
    /// Fails when the processor cannot go on.
    pub fn run(&mut self, host: &dyn Host) -> Result<Ending> {
        let ending = self.go(host);
        if !matches!(ending, Ok(Ending::Ready)) {
            self.machine.orders.end();
        }
        ending
    }

    fn go(&mut self, host: &dyn Host) -> Result<Ending> {
        loop {
            match self.processor.run() {
                Ok(VcpuExit::IoOut(CALL_PORT, _)) => {
                    if let Some(ending) = self.machine.answer(self.number, host)? {
                        return Ok(ending);
                    }
                }
                Ok(VcpuExit::IoIn(_, read) | VcpuExit::MmioRead(_, read)) => read.fill(NO_DEVICE),
                Ok(VcpuExit::IoOut(..) | VcpuExit::MmioWrite(..)) => {}
                Ok(exit) => {
                    let exit = format!("{exit:?}");
                    let registers = self.processor.get_regs();
                    let at = registers.map_or(0, |registers| registers.rip);
                    return Err(Error::Processor(format!("{exit} at {at:#x}")));
                }
                Err(error) if error.errno() == rustix::io::Errno::INTR.raw_os_error() => {}
                Err(error) => return Err(failed_to("run a processor")(error)),
            }
        }
    }
}
