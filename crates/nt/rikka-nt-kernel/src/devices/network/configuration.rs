use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use rikka_nt_abi::NtStatus;

use super::links::{self, Link, Local, Route};
use super::resolver::Resolver;
use super::tables;
use crate::registry::{Key, Registry};
use crate::session::Session;
use crate::text::to_utf16_bytes;

const TEXT: u32 = 1;
const HALF: u32 = 4;
const TEXTS: u32 = 7;
const SERVICES: &str = "\\REGISTRY\\MACHINE\\SYSTEM\\CurrentControlSet\\Services";

fn set(
    registry: &Registry,
    key: &Key,
    name: &str,
    kind: u32,
    data: Vec<u8>,
) -> Result<(), NtStatus> {
    let is_same = key
        .value(name)
        .is_some_and(|value| value.kind == kind && value.data == data);
    if is_same {
        return Ok(());
    }
    registry.set_value(key, name.to_owned(), kind, data)
}

fn set_text(registry: &Registry, key: &Key, name: &str, text: &str) -> Result<(), NtStatus> {
    set(
        registry,
        key,
        name,
        TEXT,
        to_utf16_bytes(&format!("{text}\0")),
    )
}

fn set_texts(registry: &Registry, key: &Key, name: &str, text: &str) -> Result<(), NtStatus> {
    set(
        registry,
        key,
        name,
        TEXTS,
        to_utf16_bytes(&format!("{text}\0\0")),
    )
}

fn version4(address: &[u8]) -> Option<Ipv4Addr> {
    <[u8; 4]>::try_from(address).ok().map(Ipv4Addr::from)
}

struct Publisher<'a> {
    registry: &'a Registry,
    resolver: Resolver,
}

impl Publisher<'_> {
    fn host(&self, parameters: &Key) -> Result<(), NtStatus> {
        let name = rustix::system::uname();
        let name = name.nodename().to_string_lossy();
        let domain = self.resolver.domains.first().map_or("", String::as_str);
        set_text(self.registry, parameters, "Hostname", &name)?;
        set_text(self.registry, parameters, "NV Hostname", &name)?;
        set_text(self.registry, parameters, "Domain", domain)?;
        set_text(
            self.registry,
            parameters,
            "SearchList",
            &self.resolver.domains.join(","),
        )?;
        let servers = self.resolver.servers(IpAddr::is_ipv4);
        set_text(self.registry, parameters, "NameServer", &servers)
    }

    fn interface(
        &self,
        parameters: &Arc<Key>,
        link: &Link,
        locals: &[Local],
        routes: &[Route],
    ) -> Result<(), NtStatus> {
        let identifier = tables::guid(link).braced().to_string().to_uppercase();
        let path = format!("Adapters\\{identifier}");
        let (adapter, _) = self.registry.create(Some(parameters), &path, true, "")?;
        let settings = format!("Tcpip\\Parameters\\Interfaces\\{identifier}");
        set_texts(self.registry, &adapter, "IpConfig", &settings)?;
        let path = format!("Interfaces\\{identifier}");
        let (key, _) = self.registry.create(Some(parameters), &path, true, "")?;
        let context = format!("{:#010x}", link.index);
        set_texts(self.registry, &key, "NTEContextList", &context)?;
        let domain = self.resolver.domains.first().map_or("", String::as_str);
        let has_way_out = |route: &&Route| route.index == link.index && route.prefix == 0;
        let gateway = routes
            .iter()
            .find(has_way_out)
            .and_then(|route| version4(route.gateway.as_deref()?));
        let local = locals.iter().find(|local| local.index == link.index);
        let address = local
            .and_then(|local| version4(&local.address))
            .unwrap_or(Ipv4Addr::UNSPECIFIED);
        let mask = local.map_or(0, |local| {
            u32::MAX
                .checked_shl(32 - u32::from(local.prefix))
                .unwrap_or_default()
        });
        set(self.registry, &key, "EnableDHCP", HALF, vec![0; 4])?;
        set_text(self.registry, &key, "Domain", domain)?;
        set_text(
            self.registry,
            &key,
            "NameServer",
            &self.resolver.servers(IpAddr::is_ipv4),
        )?;
        set_texts(self.registry, &key, "IPAddress", &address.to_string())?;
        set_texts(
            self.registry,
            &key,
            "SubnetMask",
            &Ipv4Addr::from(mask).to_string(),
        )?;
        let gateway = gateway.map(|gateway| gateway.to_string());
        set_texts(
            self.registry,
            &key,
            "DefaultGateway",
            gateway.as_deref().unwrap_or_default(),
        )
    }

    fn run(&self) -> Result<(), NtStatus> {
        let read = |_| NtStatus::UNSUCCESSFUL;
        let links = links::links().map_err(read)?;
        let locals = links::locals(libc::AF_INET).map_err(read)?;
        let routes = links::routes(libc::AF_INET).map_err(read)?;
        let parameters = self
            .registry
            .open(None, &format!("{SERVICES}\\Tcpip\\Parameters"))?;
        self.host(&parameters)?;
        for link in links.iter().filter(|link| tables::is_up(link)) {
            self.interface(&parameters, link, &locals, &routes)?;
        }
        Ok(())
    }
}

pub(super) fn publish() {
    let publisher = Publisher {
        registry: &Session::current().registry,
        resolver: Resolver::read(),
    };
    if let Err(status) = publisher.run() {
        tracing::warn!(%status, "failed to publish network configuration");
    }
}
