use std::sync::atomic::{AtomicBool, Ordering};

use rikka_vulkan::vk;

use crate::fences;

static IS_LOST: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_lost() -> bool {
    IS_LOST.load(Ordering::Acquire)
}

pub(crate) fn noting_loss<T>(done: Result<T, vk::Result>) -> Result<T, vk::Result> {
    let is_lost = matches!(done, Err(vk::Result::ERROR_DEVICE_LOST));
    if is_lost && !IS_LOST.swap(true, Ordering::AcqRel) {
        tracing::error!("lost the graphics processor: devices of the program are removed");
        fences::lose_all();
    }
    done
}
