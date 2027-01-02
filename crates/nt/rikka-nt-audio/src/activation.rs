use std::sync::Arc;

use rikka_nt_com::{Foreign, Guid, HResult, Interface, Outcome, make, query};
use rikka_nt_com::{status_of, text_at, this};
use rikka_nt_kernel::function_table;
use rikka_nt_kernel::subsystem::{User, Width};
use rikka_nt_shared::Mutex;

use crate::device::Device;
use crate::endpoint::{Direction, Endpoint};
use crate::path;

const OPERATION: Interface = Interface {
    id: Guid::new("72a22d78-cde4-431d-b8cc-843a71199b6d"),
    extends: &[],
    methods: || function_table! { GetActivateResult => result, }.to_vec(),
};

#[derive(Debug)]
struct Operation {
    result: HResult,
    object: Mutex<Option<u64>>,
}

sound_class!(Operation: OPERATION);

fn device_named(name: &str) -> Outcome<Device> {
    let lowercase = name.to_ascii_lowercase();
    if let Some(endpoint) = Endpoint::find(&lowercase)? {
        return Ok(Device {
            endpoint,
            is_default: false,
        });
    }
    let named = Direction::BOTH
        .into_iter()
        .find(|direction| lowercase.contains(path::class_of(*direction)));
    match named {
        Some(direction) => Device::default(direction),
        None => {
            tracing::debug!(name, "no such sound device to activate");
            Err(HResult::NOT_FOUND)
        }
    }
}

pub(crate) fn activate(
    path: u64,
    id: User<Guid>,
    _parameters: u64,
    handler: u64,
    to: User<u64>,
) -> u32 {
    const COMPLETED: usize = 3;
    let done = || {
        let handler = Foreign::new(handler)?;
        let cell = Cell::new()?;
        let activated = device_named(&text_at(path)?)
            .and_then(|device| device.activate(&id.read()?, User::new(cell.0)));
        let operation = make(Arc::new(Operation {
            result: activated.unwrap_or_else(|result| result),
            object: Mutex::new(activated.is_ok().then(|| cell.read()).transpose()?),
        }))?;
        Width::of_process().write(to.address(), operation)?;
        handler.call(COMPLETED, &[operation])?;
        handler.release();
        Ok(HResult::OK)
    };
    status_of(done())
}

struct Cell(u64);

impl Cell {
    fn new() -> Outcome<Self> {
        use rikka_nt_kernel::subsystem::{Protect, allocate};
        const LEN: usize = 0x1000;
        Ok(Self(allocate(LEN, Protect::READ_WRITE)?.start as u64))
    }

    fn read(&self) -> Outcome<u64> {
        Ok(Width::of_process().read(self.0)?)
    }
}

impl Drop for Cell {
    fn drop(&mut self) {
        let _ = rikka_nt_kernel::subsystem::release(self.0 as usize);
    }
}

fn result(operation: u64, result: User<u32>, to: User<u64>) -> u32 {
    let done = || {
        let operation = this::<Operation>(operation)?;
        result.write(operation.result.0)?;
        let object = operation.object.lock().unwrap_or_default();
        Width::of_process().write(to.address(), 0)?;
        if object != 0 {
            query(object, &UNKNOWN, to)?;
        }
        Ok(HResult::OK)
    };
    status_of(done())
}

const UNKNOWN: Guid = Guid::new("00000000-0000-0000-c000-000000000046");

pub(crate) fn no_class(_class: u64, _id: u64, to: User<u64>) -> u32 {
    let _ = Width::of_process().write(to.address(), 0);
    status_of(Err(HResult::CLASS_NOT_AVAILABLE))
}
