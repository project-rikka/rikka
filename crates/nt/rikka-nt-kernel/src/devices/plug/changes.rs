use rikka_nt_abi::NtStatus;

use super::configuration::Answer;
use super::input::Input;
use crate::drivers;
use crate::hardware::{Interface, Value, key, problem};
use crate::session::Session;

const CLASSES: &str = "\\Registry\\Machine\\System\\CurrentControlSet\\Control\\Class";

fn answered(text: Result<String, NtStatus>) -> Answer {
    match text {
        Ok(text) => Answer::of_text(&text),
        Err(status) => Answer::failed(status),
    }
}

pub(super) fn create(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    const IS_PLANNED: u32 = 2;
    const IS_TO_COMPLETE: u32 = 4;
    let flags = input.word()?;
    let id = input.name()?;
    let has = |flag: u32| flags & flag != 0;
    let made = drivers::create_device(&id, has(IS_TO_COMPLETE), has(IS_PLANNED));
    Ok(answered(made))
}

fn name_and_wish(input: &mut Input<'_>) -> Result<(String, u32), NtStatus> {
    let (_flags, _kind) = (input.word()?, input.word()?);
    Ok((input.name()?, input.word()?))
}

pub(super) fn act(input: &mut Input<'_>) -> Result<(), NtStatus> {
    let (id, _) = name_and_wish(input)?;
    drivers::start_device(&id)
}

pub(super) fn remove(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    const DISABLES: u32 = 3;
    let (id, wish) = name_and_wish(input)?;
    let problem = if wish == DISABLES {
        problem::DISABLED
    } else {
        problem::NOT_INSTALLED
    };
    let removed = drivers::stop_device(&id, problem);
    Ok(answered(removed.map(|()| String::new())))
}

pub(super) fn uninstall(input: &mut Input<'_>) -> Result<(), NtStatus> {
    let (_flags, _kind) = (input.word()?, input.word()?);
    drivers::uninstall_device(&input.name()?)
}

pub(super) fn register_interface(input: &mut Input<'_>) -> Result<Answer, NtStatus> {
    let _flags = input.word()?;
    let class = input.id()?;
    let id = input.name()?;
    let interface = Interface {
        reference: input.text()?,
        ..Interface::plain(class)
    };
    let tree = Session::current().hardware.tree();
    let device = tree.device(&id).ok_or(NtStatus::NO_SUCH_DEVICE);
    Ok(answered(
        device.map(|device| device.interface_path(&interface)),
    ))
}

pub(super) fn ensure_driver_key(id: &str) -> Result<(), NtStatus> {
    const MOST: usize = 10000;
    let session = Session::current();
    let mut device = {
        let tree = session.hardware.tree();
        let device = tree.device(id).ok_or(NtStatus::NO_SUCH_DEVICE)?;
        device.clone()
    };
    if device.driver_path().is_some() {
        return Ok(());
    }
    let class = match device.properties.get(key::CLASS_ID) {
        Some(Value::Id(class)) => class.braced().to_string(),
        _ => return Err(NtStatus::OBJECT_NAME_NOT_FOUND),
    };
    let path = |number: usize| format!("{CLASSES}\\{class}\\{number:04}");
    let is_free = |number: &usize| session.registry.open(None, &path(*number)).is_err();
    let number = (0..MOST).find(is_free);
    let number = number.ok_or(NtStatus::INSUFFICIENT_RESOURCES)?;
    session.registry.ensure(&path(number))?;
    let driver = Value::Text(format!("{class}\\{number:04}"));
    device.properties.set(key::DRIVER_KEY, driver.clone());
    let mut tree = session.hardware.tree();
    tree.set_property(id, key::DRIVER_KEY, Some(driver));
    drop(tree);
    device.describe(&session.registry)
}
