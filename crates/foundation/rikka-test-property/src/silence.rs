use std::any::Any;
use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe, PanicHookInfo};
use std::sync::Once;

use crate::source::Source;

thread_local! {
    static CAPTURED: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
}

static HOOK: Once = Once::new();

fn install() {
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let capturing = CAPTURED
                .try_with(|captured| {
                    let mut captured = captured.borrow_mut();
                    match captured.as_mut() {
                        Some(slot) => {
                            *slot = Some(describe(info));
                            true
                        }
                        None => false,
                    }
                })
                .unwrap_or(false);
            if !capturing {
                previous(info);
            }
        }));
    });
}

fn describe(info: &PanicHookInfo<'_>) -> String {
    let message = payload_text(info.payload());
    match info.location() {
        Some(location) => format!("{message} at {location}"),
        None => message,
    }
}

fn payload_text(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "panic with a non-text payload".to_owned()
    }
}

pub(crate) fn execute(case: &dyn Fn(&mut Source), source: &mut Source) -> Option<String> {
    install();
    let outer = CAPTURED.with(|captured| captured.borrow_mut().replace(None));
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| case(source)));
    let message = CAPTURED.with(|captured| std::mem::replace(&mut *captured.borrow_mut(), outer));
    match outcome {
        Ok(()) => None,
        Err(payload) => Some(message.flatten().unwrap_or_else(|| payload_text(&*payload))),
    }
}
