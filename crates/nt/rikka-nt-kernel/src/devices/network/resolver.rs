use std::fs;
use std::net::IpAddr;

#[derive(Debug, Default)]
pub(crate) struct Resolver {
    pub(super) servers: Vec<IpAddr>,
    pub(super) domains: Vec<String>,
}

impl Resolver {
    pub(crate) fn read() -> Self {
        let mut resolver = Self::default();
        let text = fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            match words.next() {
                Some("nameserver") => {
                    resolver
                        .servers
                        .extend(words.filter_map(|word| word.parse::<IpAddr>().ok()));
                }
                Some("search" | "domain") => {
                    resolver.domains = words.map(str::to_owned).collect();
                }
                _ => {}
            }
        }
        resolver
    }

    pub(crate) fn is_at(&self, address: IpAddr) -> bool {
        self.servers.contains(&address)
    }

    pub(super) fn servers(&self, is_wanted: impl Fn(&IpAddr) -> bool) -> String {
        self.servers
            .iter()
            .filter(|server| is_wanted(server))
            .map(IpAddr::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }
}
