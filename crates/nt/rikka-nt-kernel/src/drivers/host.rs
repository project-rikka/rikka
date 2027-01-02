use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::thread::Builder;
use std::{fs, io};

use rikka_nt_abi::NtStatus;
use rikka_nt_domains::{decode, prepare};
use rikka_nt_machine::{Ending, Host, Machine, Processor, Refusal, Result, Size, Start};
use rikka_nt_ring0_abi::{NoticeKind, OrderKind, RESULT_AT, Service};
use rikka_nt_shared::{Private, spawn};
use rikka_sync::WorkQueue;

use super::loader::Loader;
use super::system_calls::{self, Answer};
use super::{
    Module, State, current, device, domains, library, objects, pages, plug, supply, traces,
};
use crate::installation;
use crate::process::Process;
use crate::session::Session;
use crate::shared_data::{interrupt_time, set_seed_version, system_time};
use crate::text::from_utf16_bytes;
use crate::topology::Topology;

static MACHINE: OnceLock<Arc<Machine>> = OnceLock::new();
static LOADER: OnceLock<Loader> = OnceLock::new();

type Job = Box<dyn FnOnce() + Send>;

pub(super) fn run_aside(job: impl FnOnce() + Send + 'static) -> io::Result<()> {
    static WAITING: WorkQueue<VecDeque<Job>> = WorkQueue::new(VecDeque::new());
    const NAME: &str = "rikka-nt-driver";
    let serve = || {
        let _private = Private::enter();
        WAITING.serve(|job| {
            job();
            system_calls::forget_client();
        });
    };
    let started = WAITING.submit(
        usize::MAX,
        |jobs| jobs.push_back(Box::new(job)),
        || spawn(Builder::new().name(NAME.to_owned()), serve).map(drop),
    );
    match started {
        Err(error) if !error.stranded.is_empty() => Err(error.source),
        _ => Ok(()),
    }
}

pub(super) fn failed(error: rikka_nt_machine::Error) -> NtStatus {
    tracing::error!("machine of drivers failed: {error}");
    NtStatus::UNSUCCESSFUL
}

struct System;

impl Host for System {
    fn serve(
        &self,
        machine: &Machine,
        service: Service,
        [first, second, third, fourth]: [u64; 4],
    ) -> Result<u64, Refusal> {
        let _shared = Private::leave();
        let text = |address: u64, len: u64| {
            let bytes = machine.read(address, len as usize).map_err(failed)?;
            from_utf16_bytes(&bytes)
        };
        let names = &current().names;
        let given = [first, second, third, fourth];
        let served = match service {
            Service::NameDevice => {
                text(first, second).and_then(|name| names.name(&name, third).map(|()| 0))
            }
            Service::ForgetDevice => {
                names.forget(first);
                Ok(0)
            }
            Service::FindDevice => text(first, second).and_then(|name| {
                let found = names.find(&name);
                found
                    .map(|(device, _)| device)
                    .ok_or(NtStatus::OBJECT_NAME_NOT_FOUND)
            }),
            Service::Link => text(first, second).and_then(|name| {
                let target = text(third, fourth)?;
                names.link(&name, target).map(|()| 0)
            }),
            Service::Unlink => text(first, second).and_then(|name| names.unlink(&name).map(|()| 0)),
            Service::DescribeProcess => objects::describe_process(machine, first, second),
            Service::DescribeThread => objects::describe_thread(machine, first, second),
            Service::DescribeVolume => objects::describe_volume(machine, first, second),
            Service::BringPage => pages::bring(machine, given),
            Service::HoldPage => pages::hold([first, second, third]),
            Service::LetGoOfPage => {
                pages::let_go(machine, first);
                Ok(0)
            }
            Service::WantNotices => {
                current().wanted.store(first, Ordering::Release);
                if first & NoticeKind::PowerChanged.bit() != 0 {
                    supply::follow_once();
                }
                Ok(0)
            }
            Service::CallProgram => objects::call_program(machine, given),
            Service::BringHandle => objects::bring_handle(machine, given),
            Service::HandToProcess => objects::hand_to_process(given),
            Service::ReadBus => objects::read_bus(machine, given),
            Service::WriteTrace => traces::write(machine, first),
            Service::DeviceGone => plug::gone(machine, [first, second]),
            Service::InterfaceChanged => plug::interface_changed(machine, first),
            Service::SetSeedVersion => {
                set_seed_version(first);
                Ok(0)
            }
            Service::PrepareDomain => domains::convert(machine, given, prepare),
            Service::DecodeDomain => domains::convert(machine, given, decode),
            Service::DeviceFound
            | Service::ShareMemory
            | Service::MapIntoProcess
            | Service::UnmapFromProcess
            | Service::WaitForHandles
            | Service::ShareSection
            | Service::UnshareSection => Err(NtStatus::INVALID_DEVICE_REQUEST),
        };
        served.map_err(|NtStatus(status)| Refusal(status))
    }

    fn serve_later(&self, _: &Machine, service: Service, given: [u64; 3], token: u64) {
        let work = move || {
            let served = with_machine(|machine| {
                let served = serve_slowly(machine, service, given);
                let status = match served {
                    Ok(result) => {
                        let told = machine.write(token + RESULT_AT, &result.to_le_bytes());
                        told.map_err(failed)?;
                        0
                    }
                    Err(NtStatus(status)) => status,
                };
                let finished = machine.post(OrderKind::Finish, [token, 0, status.into()]);
                finished.map_err(failed)
            });
            if let Err(status) = served {
                tracing::error!(%status, "failed to answer drivers");
            }
        };
        if let Err(error) = run_aside(work) {
            tracing::error!("failed to start a thread for drivers: {error}");
        }
    }

    fn call(&self, machine: &Machine, given: [u64; 5]) -> Option<u32> {
        match system_calls::call(machine, given) {
            Answer::Now(NtStatus(status)) => Some(status),
            Answer::Later => None,
        }
    }

    fn answered(&self, token: u64) {
        device::answered(token);
    }

    fn completed(&self, machine: &Machine, cookie: u64, status: u32, information: u64) {
        device::completed(machine, cookie, status, information);
    }
}

fn serve_slowly(machine: &Machine, service: Service, given: [u64; 3]) -> Result<u64, NtStatus> {
    let _shared = Private::leave();
    match service {
        Service::DeviceFound => plug::found(machine, given[0]),
        Service::ShareMemory => pages::share(machine, given),
        Service::MapIntoProcess => pages::map_into(machine, given),
        Service::UnmapFromProcess => pages::unmap_from(given),
        Service::ShareSection => objects::share_section(machine, given),
        Service::UnshareSection => objects::unshare_section(machine, given[0]),
        Service::WaitForHandles => system_calls::wait(machine, given),
        _ => Err(NtStatus::INVALID_DEVICE_REQUEST),
    }
}

const MEMORY_LEN: u64 = 2 << 30;
const SHARED_PAGE: u64 = 0x7ffe_0000;

fn run(mut processor: Processor, tell: &Sender<Result<Ending>>) {
    let _private = Private::enter();
    loop {
        let ended = processor.run(&System);
        let goes_on = matches!(ended, Ok(Ending::Ready));
        if tell.send(ended).is_err() || !goes_on {
            return;
        }
    }
}

fn start() -> Option<Receiver<Result<Ending>>> {
    let Some(path) = current().kernel() else {
        tracing::error!("kernel of drivers is not installed");
        return None;
    };
    let kernel = fs::read(path)
        .inspect_err(|error| tracing::error!("failed to read {}: {error}", path.display()))
        .ok()?;
    let release = installation::release(&Session::current().registry)
        .inspect_err(|error| tracing::error!("failed to tell the release of Windows: {error}"))
        .ok()?;
    let start = Start {
        interrupt_time: interrupt_time(),
        system_time: system_time() as u64,
        release,
        shared_page: SHARED_PAGE,
    };
    let size = Size {
        memory: MEMORY_LEN,
        processors: Topology::current().processor_count() as u8,
    };
    let (machine, processors) = Machine::new(&kernel, &library::lent(), size, start)
        .inspect_err(|error| tracing::error!("failed to start machine of drivers: {error}"))
        .ok()?;
    let _ = MACHINE.set(machine.clone());
    let _ = LOADER.set(Loader::new(machine));
    let (tell, endings) = channel();
    for (number, processor) in processors.into_iter().enumerate() {
        let tell = tell.clone();
        let thread = Builder::new().name(format!("rikka-nt-ring0-{number}"));
        spawn(thread, move || run(processor, &tell))
            .inspect_err(|error| tracing::error!("failed to start a processor: {error}"))
            .ok()?;
    }
    Some(endings)
}

fn follow(endings: &Receiver<Result<Ending>>) -> NtStatus {
    loop {
        match endings.recv() {
            Ok(Ok(Ending::Ready)) => {
                let _shared = Private::leave();
                let kernel_len = MACHINE.get().map_or(0, |machine| machine.kernel_len());
                current().add_module(&Module::of_kernel(kernel_len));
                current().become_state(State::Running(Process::current_shared()));
            }
            Ok(Ok(Ending::Stopped { code, parameters })) => {
                tracing::error!("drivers stopped: {code:#010x} {parameters:x?}");
                return NtStatus::UNSUCCESSFUL;
            }
            Ok(Ok(_)) => {}
            Ok(Err(error)) => {
                tracing::error!("machine of drivers failed: {error}");
                return NtStatus::UNSUCCESSFUL;
            }
            Err(_) => return NtStatus::UNSUCCESSFUL,
        }
    }
}

pub(super) fn machine() -> Result<Arc<Machine>, NtStatus> {
    MACHINE.get().cloned().ok_or(NtStatus::UNSUCCESSFUL)
}

pub(super) fn with_machine<T>(
    job: impl FnOnce(&Machine) -> Result<T, NtStatus>,
) -> Result<T, NtStatus> {
    let _private = Private::enter();
    job(MACHINE.get().ok_or(NtStatus::UNSUCCESSFUL)?)
}

pub(super) fn with_loader<T>(
    job: impl FnOnce(&Loader) -> Result<T, NtStatus>,
) -> Result<T, NtStatus> {
    let _private = Private::enter();
    job(LOADER.get().ok_or(NtStatus::UNSUCCESSFUL)?)
}

pub(super) fn serve() -> u32 {
    let _private = Private::enter();
    let status = start().map_or(NtStatus::NOT_SUPPORTED, |endings| follow(&endings));
    let _shared = Private::leave();
    current().become_state(State::Failed(status));
    status.0
}
