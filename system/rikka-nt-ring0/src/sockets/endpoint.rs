use core::ptr;

use rikka_nt_ring0_abi::SYSTEM_HANDLES;

use super::AddressOf;
use super::line::Control;
use crate::attributes::{Attributes, attribute};
use crate::exports::{invoke, zw};
use crate::status::{END_OF_FILE, INSUFFICIENT_RESOURCES, SUCCESS};
use crate::text::Text;

const PATH: &str = r"\Device\Afd\Endpoint";

mod code {
    pub(super) const BIND: u32 = 0x1_2003;
    pub(super) const CONNECT: u32 = 0x1_2007;
    pub(super) const START_LISTEN: u32 = 0x1_200b;
    pub(super) const WAIT_FOR_LISTEN: u32 = 0x1_200c;
    pub(super) const ACCEPT: u32 = 0x1_2010;
    pub(super) const DISCONNECT: u32 = 0x1_202b;
    pub(super) const GET_ADDRESS: u32 = 0x1_202f;
    pub(super) const GET_REMOTE_ADDRESS: u32 = 0x1_203f;
    pub(super) const AWAIT_ROUTE_CHANGE: u32 = 0x1_20af;
    pub(super) const AWAIT_ADDRESS_CHANGE: u32 = 0x1_20b7;
    pub(super) const OPTION: u32 = 0x1_20bf;
}

pub(super) const ROUTE_CHANGE: u32 = 0x2800_0010;
pub(super) const ADDRESS_CHANGE: u32 = 0x2800_0017;

const STOPS_SENDING: u32 = 1;
const STOPS_RECEIVING: u32 = 2;

#[repr(C)]
struct Packet {
    next: u32,
    flags: u8,
    name_len: u8,
    value_len: u16,
    name: [u8; 16],
    flags_of_endpoint: u32,
    group: u32,
    family: u32,
    kind: u32,
    protocol: u32,
    device_len: u32,
}

#[derive(Clone, Copy)]
pub(super) struct Endpoint(u64);

pub(super) struct Arrived {
    number: u32,
    pub(super) address: AddressOf,
}

impl Endpoint {
    pub(super) fn open(family: u16, kind: u16, protocol: u32) -> Result<Self, u32> {
        const READS_AND_WRITES: u64 = 0xc010_0000;
        const IS_SHARED: u64 = 3;
        const OPENS_OR_MAKES: u64 = 3;
        const NAME: [u8; 16] = *b"AfdOpenPacketXX\0";
        let packet = Packet {
            next: 0,
            flags: 0,
            name_len: NAME.len() as u8 - 1,
            value_len: 24,
            name: NAME,
            flags_of_endpoint: 0,
            group: 0,
            family: family.into(),
            kind: kind.into(),
            protocol,
            device_len: 0,
        };
        let mut path = Text::new(PATH.len()).ok_or(INSUFFICIENT_RESOURCES)?;
        path.add_plain(PATH);
        let named = Attributes::named(path.as_unicode(), attribute::IS_KERNEL_HANDLE);
        let (mut handle, mut block) = (0_u64, [0_u64; 2]);
        let given = [
            (&raw mut handle) as u64,
            READS_AND_WRITES,
            named.address(),
            (&raw mut block) as u64,
            0,
            0,
            IS_SHARED,
            OPENS_OR_MAKES,
            0,
            (&raw const packet) as u64,
            size_of::<Packet>() as u64,
        ];
        match invoke(zw!("ZwCreateFile"), &given) {
            SUCCESS => Ok(Self(handle)),
            status => Err(status),
        }
    }

    pub(super) fn close(self) {
        invoke(zw!("ZwClose"), &[self.0]);
    }

    fn control(self, code: u32, input: (u64, u64), output: (u64, u64)) -> Result<u64, u32> {
        let mut block = [0_u64; 2];
        let given = [
            self.0,
            0,
            0,
            0,
            (&raw mut block) as u64,
            code.into(),
            input.0,
            input.1,
            output.0,
            output.1,
        ];
        match invoke(zw!("ZwDeviceIoControlFile"), &given) {
            SUCCESS => Ok(unsafe { (&raw const block[1]).read_volatile() }),
            status => Err(status),
        }
    }

    fn tell<T>(self, code: u32, input: &T) -> Result<(), u32> {
        let input = (ptr::from_ref(input) as u64, size_of::<T>() as u64);
        self.control(code, input, (0, 0)).map(drop)
    }

    pub(super) fn bind(self, address: &AddressOf) -> Result<(), u32> {
        #[repr(C)]
        struct Binding {
            share: u32,
            address: [u8; AddressOf::ROOM],
        }
        let binding = Binding {
            share: 0,
            address: address.bytes,
        };
        let mut bound = [0_u8; AddressOf::ROOM];
        let input = (
            (&raw const binding) as u64,
            (size_of::<u32>() + address.len()) as u64,
        );
        let output = ((&raw mut bound) as u64, bound.len() as u64);
        self.control(code::BIND, input, output).map(drop)
    }

    pub(super) fn listen(self) -> Result<(), u32> {
        const WAITING: u32 = 128;
        self.tell(code::START_LISTEN, &[0_u32, WAITING, 0])
    }

    pub(super) fn connect(self, address: &AddressOf) -> Result<(), u32> {
        #[repr(C)]
        struct Connecting {
            shares: u64,
            root: u64,
            socket: u64,
            address: [u8; AddressOf::ROOM],
        }
        let connecting = Connecting {
            shares: 0,
            root: 0,
            socket: 0,
            address: address.bytes,
        };
        self.tell(code::CONNECT, &connecting)
    }

    pub(super) fn wait_for_arrival(self) -> Result<Arrived, u32> {
        #[repr(C)]
        struct Told {
            number: u32,
            address: [u8; AddressOf::ROOM],
        }
        let mut told = Told {
            number: 0,
            address: [0; AddressOf::ROOM],
        };
        let output = ((&raw mut told) as u64, size_of::<Told>() as u64);
        self.control(code::WAIT_FOR_LISTEN, (0, 0), output)?;
        Ok(Arrived {
            number: told.number,
            address: AddressOf {
                bytes: told.address,
            },
        })
    }

    pub(super) fn accept(self, arrived: &Arrived, into: Self) -> Result<(), u32> {
        #[repr(C)]
        struct Accepting {
            share: u32,
            number: u32,
            into: u64,
        }
        let accepting = Accepting {
            share: 0,
            number: arrived.number,
            into: into.0 - SYSTEM_HANDLES,
        };
        self.tell(code::ACCEPT, &accepting)
    }

    pub(super) fn stop_sending(self) -> Result<(), u32> {
        self.tell(code::DISCONNECT, &[STOPS_SENDING, 0, 0, 0])
    }

    pub(super) fn stop(self) -> Result<(), u32> {
        self.tell(
            code::DISCONNECT,
            &[STOPS_SENDING | STOPS_RECEIVING, 0, 0, 0],
        )
    }

    pub(super) fn cancel(self) {
        let mut block = [0_u64; 2];
        let given = [self.0, 0, (&raw mut block) as u64];
        invoke(zw!("ZwCancelIoFileEx"), &given);
    }

    fn address(self, code: u32) -> Result<AddressOf, u32> {
        let mut address = AddressOf {
            bytes: [0; AddressOf::ROOM],
        };
        let output = ((&raw mut address) as u64, AddressOf::ROOM as u64);
        self.control(code, (0, 0), output).map(|_| address)
    }

    pub(super) fn local_address(self) -> Result<AddressOf, u32> {
        self.address(code::GET_ADDRESS)
    }

    pub(super) fn remote_address(self) -> Result<AddressOf, u32> {
        self.address(code::GET_REMOTE_ADDRESS)
    }

    pub(super) fn await_change(self, wanted: u32) -> Result<u64, u32> {
        let code = match wanted {
            ROUTE_CHANGE => code::AWAIT_ROUTE_CHANGE,
            _ => code::AWAIT_ADDRESS_CHANGE,
        };
        self.control(code, (0, 0), (0, 0))
    }

    pub(super) fn change_option(self, control: &Control) -> Result<u64, u32> {
        #[repr(C)]
        struct Question {
            request: u32,
            level: u32,
            code: u32,
            is_for_endpoint: u32,
            input: [u64; 2],
        }
        let question = Question {
            request: control.request + 1,
            level: control.level,
            code: control.code,
            is_for_endpoint: 1,
            input: control.input,
        };
        let input = ((&raw const question) as u64, size_of::<Question>() as u64);
        let [to, room] = control.output;
        self.control(code::OPTION, input, (to, room))
    }

    unsafe fn transfer(
        self,
        service: crate::exports::SystemCallNumber,
        place: *mut u8,
        len: u64,
    ) -> Result<u64, u32> {
        let mut block = [0_u64; 2];
        let given = [
            self.0,
            0,
            0,
            0,
            (&raw mut block) as u64,
            place as u64,
            len,
            0,
            0,
        ];
        match invoke(service, &given) {
            SUCCESS => Ok(unsafe { (&raw const block[1]).read_volatile() }),
            status => Err(status),
        }
    }

    pub(super) unsafe fn receive(self, to: *mut u8, room: u64) -> Result<u64, u32> {
        match unsafe { self.transfer(zw!("ZwReadFile"), to, room) } {
            Err(END_OF_FILE) => Ok(0),
            result => result,
        }
    }

    pub(super) unsafe fn send(self, from: *mut u8, len: u64) -> Result<u64, u32> {
        unsafe { self.transfer(zw!("ZwWriteFile"), from, len) }
    }
}
