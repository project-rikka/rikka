use rikka_engine_protocol::memory;
use rikka_engine_protocol::messages::set_filter_lists::List;
use rikka_engine_protocol::messages::{ConfigureBlocking, SetFilterLists, to_engine};

use crate::error::{Error, Result};
use crate::runtime::Runtime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilterList<'a> {
    pub text: &'a str,
    pub trusted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blocking {
    pub enabled: bool,
    pub allowed_sites: Vec<String>,
    pub allowed_private_sites: Vec<String>,
}

impl Runtime {
    pub fn set_filter_lists(&self, lists: &[FilterList<'_>], resources: &str) -> Result<()> {
        let joined = |trusted: bool| {
            let texts: Vec<&str> = lists
                .iter()
                .filter(|list| list.trusted == trusted)
                .map(|list| list.text)
                .collect();
            texts.join("\n")
        };
        let descriptors = [joined(false).as_str(), joined(true).as_str(), resources]
            .into_iter()
            .map(|text| memory::write(text.as_bytes()).map_err(Error::Memory))
            .collect::<Result<Vec<_>>>()?;
        self.0.gate.send_with(
            to_engine::Message::SetFilterLists(SetFilterLists {
                lists: vec![
                    List {
                        fd: 0,
                        trusted: false,
                    },
                    List {
                        fd: 1,
                        trusted: true,
                    },
                ],
                resources: Some(2),
            }),
            descriptors,
        );
        Ok(())
    }

    pub fn configure_blocking(&self, blocking: &Blocking) {
        self.send(to_engine::Message::ConfigureBlocking(ConfigureBlocking {
            enabled: blocking.enabled,
            allowed_sites: blocking.allowed_sites.clone(),
            allowed_incognito_sites: blocking.allowed_private_sites.clone(),
        }));
    }
}
