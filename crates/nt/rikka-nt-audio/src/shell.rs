use std::sync::Arc;

use rikka_nt_com::{Class, Guid, HResult, Interface, Outcome, class_object, hand_out, status_of};
use rikka_nt_kernel::subsystem::{User, Width};

use crate::activation::UNKNOWN;

const PART_OF_SHELL: Guid = Guid::new("8d9945c3-a621-4f52-8641-6d8b755f42e2");

const PLAIN: Interface = Interface {
    id: UNKNOWN,
    extends: &[],
    methods: Vec::new,
};

#[derive(Debug)]
struct PartOfShell;

impl Class for PartOfShell {
    const INTERFACES: &'static [&'static Interface] = &[&PLAIN];
}

fn part_of_shell(id: &Guid, to: User<u64>) -> Outcome {
    hand_out(Arc::new(PartOfShell), id, to)
}

pub(crate) fn class_of(class: User<Guid>, id: User<Guid>, to: User<u64>) -> u32 {
    let done = || {
        Width::of_process().write(to.address(), 0)?;
        if class.read()? != PART_OF_SHELL {
            return Err(HResult::CLASS_NOT_AVAILABLE);
        }
        class_object(part_of_shell, &id.read()?, to)
    };
    status_of(done())
}
