use std::collections::HashMap;

use rikka_wayland_scanner::{Arg, Interface};

const PROTOCOLS: &str = "../../crates/foundation/rikka-wayland-protocols/xml";

pub(crate) struct Protocols {
    interfaces: HashMap<String, Interface>,
    choices: HashMap<String, Vec<u32>>,
}

impl Protocols {
    pub(crate) fn read() -> Protocols {
        let files =
            rikka_wayland_scanner::protocols(PROTOCOLS.as_ref()).expect("the protocols are listed");
        let interfaces: HashMap<String, Interface> = rikka_wayland_scanner::read(&files)
            .expect("the protocols are readable")
            .into_iter()
            .flat_map(|protocol| protocol.interfaces)
            .map(|interface| (interface.name.clone(), interface))
            .collect();
        let choices = interfaces
            .values()
            .flat_map(|interface| {
                interface.enums.iter().map(|known| {
                    let values = known.entries.iter().map(|entry| entry.value).collect();
                    (format!("{}.{}", interface.name, known.name), values)
                })
            })
            .collect();
        Protocols {
            interfaces,
            choices,
        }
    }

    pub(crate) fn interface(&self, name: &str) -> &Interface {
        &self.interfaces[name]
    }

    pub(crate) fn choices(&self, interface: &str, argument: &Arg) -> &[u32] {
        let Some(name) = argument.enumeration.as_deref() else {
            return &[];
        };
        match name.contains('.') {
            true => &self.choices[name],
            false => &self.choices[&format!("{interface}.{name}")],
        }
    }

    pub(crate) fn opcode(&self, interface: &str, request: &str) -> u16 {
        let requests = &self.interface(interface).requests;
        let at = requests
            .iter()
            .position(|known| known.name == request)
            .unwrap_or_else(|| panic!("{interface} has no {request}"));
        u16::try_from(at).expect("few requests")
    }
}
