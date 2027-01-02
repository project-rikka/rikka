use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::{Protect, User, allocate, call_user, release};

const CALL_PRINTER: u32 = 0x67;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum Function {
    EnableDevice = 0,
    CompleteDevice = 1,
    DisableDevice = 2,
    EnableSurface = 3,
    DisableSurface = 4,
    ResetDevice = 7,
    CopyBits = 19,
    Escape = 24,
    SendPage = 32,
    StartPage = 33,
    EndDocument = 34,
    StartDocument = 35,
    StartBanding = 57,
    NextBand = 58,
    LoadDriver = 105,
    ListFunctions = 108,
}

const FUNCTION_COUNT: usize = 0x68;

#[derive(Debug, Default)]
pub(super) struct Arguments(Vec<u8>);

impl Arguments {
    pub(super) fn word(mut self, value: u32) -> Self {
        self.0.extend(value.to_le_bytes());
        self
    }

    pub(super) fn long(mut self, value: u64) -> Self {
        self.0
            .resize(self.0.len().next_multiple_of(size_of::<u64>()), 0);
        self.0.extend(value.to_le_bytes());
        self
    }
}

fn call(function: Function, arguments: Arguments, len: usize) -> Option<Vec<u8>> {
    const HEADER_LEN: usize = 0x18;
    const LEAST_LEN: usize = 0x80;
    const OBJECT: u64 = 1;
    let whole = (HEADER_LEN + arguments.0.len()).max(LEAST_LEN);
    let header = [whole as u32, function as u32, len as u32, 0];
    let mut message: Vec<u8> = header.into_iter().flat_map(u32::to_le_bytes).collect();
    message.extend(OBJECT.to_le_bytes());
    message.extend(arguments.0);
    message.resize(whole, 0);
    let answer = call_user(CALL_PRINTER, whole, |_| message)
        .inspect_err(|status| tracing::warn!(%status, ?function, "printer driver failed"))
        .ok()?;
    tracing::debug!(?function, answer = ?answer.get(..len), "printer driver answers");
    (answer.len() >= len).then_some(answer)
}

pub(super) fn ask(function: Function, arguments: Arguments) -> Option<u32> {
    let answer = call(function, arguments, size_of::<u32>())?;
    Some(u32::from_le_bytes(*answer.first_chunk()?))
}

pub(super) fn ask_long(function: Function, arguments: Arguments) -> Option<u64> {
    let answer = call(function, arguments, size_of::<u64>())?;
    let answer = u64::from_le_bytes(*answer.first_chunk()?);
    (answer != 0).then_some(answer)
}

#[derive(Debug)]
pub(super) struct Shared {
    base: usize,
}

impl Shared {
    const LEN: usize = 0x2000;

    pub(super) fn new(len: usize) -> Option<Self> {
        let memory = allocate(len.max(1), Protect::READ_WRITE).ok()?;
        Some(Self { base: memory.start })
    }

    pub(super) fn at<T: Plain>(&self, offset: usize) -> User<T> {
        User::new((self.base + offset) as u64)
    }

    pub(super) fn address(&self) -> usize {
        self.base
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        if let Err(status) = release(self.base) {
            tracing::debug!(%status, "failed to free memory of printer driver");
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct DriverInfo {
    version: u32,
    padding: u32,
    name: u64,
    environment: u64,
    path: u64,
}

unsafe impl Plain for DriverInfo {}

pub(super) const OWN_DEVICE: u64 = 8;

pub(super) mod place {
    pub(crate) const INFO: usize = 0;
    pub(crate) const DEVICE: usize = 0x400;
    pub(crate) const PATTERNS: usize = 0x800;
    pub(crate) const NAME: usize = 0x900;
    pub(crate) const TARGET: usize = 0xb00;
    pub(crate) const START: usize = 0xb20;
    pub(crate) const SURFACE: usize = 0xb80;
}

#[derive(Debug)]
pub(super) struct Device {
    pub(super) address: u64,
    functions: Vec<bool>,
    pub(super) shared: Shared,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Order {
    pub(super) driver: User<DriverInfo>,
    pub(super) mode: u64,
    pub(super) printer: u64,
    pub(super) number: u64,
}

impl Device {
    pub(super) fn open(order: Order) -> Option<Self> {
        const INFO_LEN: u32 = 0x130;
        const DEVICE_LEN: u32 = 0x138;
        const PATTERN_COUNT: u32 = 6;
        const NO_ADDRESS: u64 = 0;
        let driver = order.driver.read().ok()?;
        let load = Arguments::default().long(driver.path).word(driver.version);
        let cookie = ask_long(Function::LoadDriver, load)?;
        let list = Arguments::default().long(cookie);
        let functions = call(
            Function::ListFunctions,
            list,
            FUNCTION_COUNT * size_of::<u32>(),
        )?;
        let functions = functions.as_chunks::<4>().0.iter();
        let functions = functions.map(|has| u32::from_le_bytes(*has) != 0).collect();
        let shared = Shared::new(Shared::LEN)?;
        let at = |offset: usize| shared.at::<u8>(offset).address();
        let enable = Arguments::default()
            .long(cookie)
            .long(order.mode)
            .long(NO_ADDRESS)
            .word(PATTERN_COUNT)
            .long(at(place::PATTERNS))
            .word(INFO_LEN)
            .long(at(place::INFO))
            .word(DEVICE_LEN)
            .long(at(place::DEVICE))
            .long(order.number)
            .long(at(place::NAME))
            .long(order.printer);
        let address = ask_long(Function::EnableDevice, enable)?;
        let device = Self {
            address,
            functions,
            shared,
        };
        let complete = Arguments::default().long(address).long(order.number);
        call(Function::CompleteDevice, complete, 0);
        Some(device)
    }

    pub(super) fn has(&self, function: Function) -> bool {
        let known = self.functions.get(function as usize);
        known.copied().unwrap_or_default()
    }

    pub(super) fn ask_if_there(&self, function: Function, arguments: Arguments) -> Option<u32> {
        const DONE: u32 = 1;
        if self.has(function) {
            ask(function, arguments)
        } else {
            Some(DONE)
        }
    }

    pub(super) fn enable_surface(&self) -> Option<u64> {
        ask_long(
            Function::EnableSurface,
            Arguments::default().long(self.address),
        )
    }

    pub(super) fn disable_surface(&self) {
        let arguments = Arguments::default().long(self.address);
        call(Function::DisableSurface, arguments, 0);
    }

    pub(super) fn close(&self) {
        let arguments = Arguments::default().long(self.address);
        call(Function::DisableDevice, arguments, 0);
    }
}
