mod device;
mod file;
mod request;
mod volume;

pub(crate) use device::{
    Device, NAMES_ITSELF, attach, create, delete, detach, find_named, forget_device, highest, link,
    lower, mark_enumerated, name_of, next_of, node_place, power_flags, queue_of, set_current,
    timer_of, unlink,
};
pub(crate) use file::{FileObject, close, forget_file, open, open_own};
pub(crate) use request::{
    CANCELLING, Completion, ControlRequest, Irp, Operation, PlugRequest, TransferRequest, allocate,
    allocate_part_of, ask, begin, begin_plug, build_control, build_transfer, call, call_and_wait,
    cancel, cancel_asked, complete, enter, free, is_synchronous, operation, prepare_call, reuse,
    send_plug, set_completion, tell_of_shutdown,
};
pub(crate) use volume::{
    FileDeed, FileOpening, Volume, ask_about_deed, ask_filters, close_watched, control_device,
    file_of_path, of_device as volume_of, stand_in as stand_in_for_file,
};

pub(crate) fn volumes_are_filtered() -> bool {
    volume::is_filtered()
}

pub(crate) const NO_SUCH_DEVICE: u32 = 0xc000_000e;

pub(crate) fn is_error(status: u32) -> bool {
    const FAILURE: u32 = 0x8000_0000;
    status & FAILURE != 0
}
