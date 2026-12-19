use std::fmt;
use std::num::NonZeroU32;

const DRI_PRIME: &str = "DRI_PRIME";
const MESA_DEVICE_SELECT: &str = "MESA_VK_DEVICE_SELECT";
const MESA_FORCE_DEFAULT: &str = "MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE";
const NVIDIA_OPTIMUS: &str = "__VK_LAYER_NV_optimus";

const NVIDIA_VENDOR: u32 = 0x10de;
const EXCLUSIVE_MARK: char = '!';
const PCI_PREFIX: &str = "pci-";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub vendor: u32,
    pub device: u32,
    pub kind: AdapterKind,
    pub pci: Option<PciAddress>,
    pub presents: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AdapterKind {
    Cpu,
    Other,
    Virtual,
    Integrated,
    Discrete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PciAddress {
    pub domain: u32,
    pub bus: u32,
    pub device: u32,
    pub function: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    filter: Option<VendorFilter>,
    pick: Option<Pick>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct VendorFilter {
    vendor: u32,
    keep: bool,
    setting: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Pick {
    target: Target,
    exclusive: bool,
    setting: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Default,
    NonDefault(NonZeroU32),
    Bus(PciAddress),
    Ids { vendor: u32, device: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub index: usize,
    pub reason: Reason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Presenting,
    Strongest,
    Selected(String),
    Unmatched(String),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("no usable GPU")]
    NoAdapter,
    #[error("{0} matches no usable GPU")]
    Unmatched(String),
}

impl Selection {
    pub fn from_env() -> Selection {
        Selection::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Selection {
        let setting = |name: &str| {
            lookup(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let mesa = setting(MESA_DEVICE_SELECT).and_then(|value| {
            parse_ids(value.trim_end_matches(EXCLUSIVE_MARK))
                .map(|target| Pick {
                    target,
                    exclusive: value.ends_with(EXCLUSIVE_MARK),
                    setting: format!("{MESA_DEVICE_SELECT}={value}"),
                })
                .or_else(|| ignored(MESA_DEVICE_SELECT, &value))
        });
        let prime = || {
            setting(DRI_PRIME).and_then(|value| {
                parse_prime(value.trim_end_matches(EXCLUSIVE_MARK))
                    .map(|target| Pick {
                        target,
                        exclusive: value.ends_with(EXCLUSIVE_MARK),
                        setting: format!("{DRI_PRIME}={value}"),
                    })
                    .or_else(|| ignored(DRI_PRIME, &value))
            })
        };
        let forced = setting(MESA_FORCE_DEFAULT).is_some_and(|value| value == "1");
        let pick = match (mesa.or_else(prime), forced) {
            (Some(pick), false) => Some(pick),
            (Some(pick), true) => Some(Pick {
                exclusive: true,
                ..pick
            }),
            (None, true) => Some(Pick {
                target: Target::Default,
                exclusive: true,
                setting: format!("{MESA_FORCE_DEFAULT}=1"),
            }),
            (None, false) => None,
        };
        let filter = setting(NVIDIA_OPTIMUS).and_then(|value| {
            let keep = match value.as_str() {
                "NVIDIA_only" => true,
                "non_NVIDIA_only" => false,
                _ => return ignored(NVIDIA_OPTIMUS, &value),
            };
            Some(VendorFilter {
                vendor: NVIDIA_VENDOR,
                keep,
                setting: format!("{NVIDIA_OPTIMUS}={value}"),
            })
        });
        Selection { filter, pick }
    }
}

pub fn choose(adapters: &[Adapter], selection: &Selection) -> Result<Chosen, Refusal> {
    let allowed: Vec<usize> = (0..adapters.len())
        .filter(|&index| {
            selection
                .filter
                .as_ref()
                .is_none_or(|filter| (adapters[index].vendor == filter.vendor) == filter.keep)
        })
        .collect();
    let default = match default_of(adapters, &allowed) {
        Some(default) => default,
        None => {
            return Err(match &selection.filter {
                Some(filter) if !adapters.is_empty() => Refusal::Unmatched(filter.setting.clone()),
                _ => Refusal::NoAdapter,
            });
        }
    };
    let Some(pick) = &selection.pick else {
        return Ok(match &selection.filter {
            Some(filter) if default.reason != Reason::Presenting => Chosen {
                index: default.index,
                reason: Reason::Selected(filter.setting.clone()),
            },
            _ => default,
        });
    };
    let mut candidates = allowed.iter().copied();
    let picked = match pick.target {
        Target::Default => Some(default.index),
        Target::NonDefault(nth) => candidates
            .filter(|&index| index != default.index && adapters[index].kind != AdapterKind::Cpu)
            .nth(nth.get() as usize - 1),
        Target::Bus(address) => candidates.find(|&index| adapters[index].pci == Some(address)),
        Target::Ids { vendor, device } => candidates
            .find(|&index| adapters[index].vendor == vendor && adapters[index].device == device),
    };
    match (picked, pick.exclusive) {
        (Some(index), _) => Ok(Chosen {
            index,
            reason: Reason::Selected(pick.setting.clone()),
        }),
        (None, true) => Err(Refusal::Unmatched(pick.setting.clone())),
        (None, false) => Ok(Chosen {
            index: default.index,
            reason: Reason::Unmatched(pick.setting.clone()),
        }),
    }
}

fn default_of(adapters: &[Adapter], allowed: &[usize]) -> Option<Chosen> {
    if let Some(&index) = allowed.iter().find(|&&index| adapters[index].presents) {
        return Some(Chosen {
            index,
            reason: Reason::Presenting,
        });
    }
    let strongest = allowed.iter().map(|&index| adapters[index].kind).max()?;
    allowed
        .iter()
        .copied()
        .find(|&index| adapters[index].kind == strongest)
        .map(|index| Chosen {
            index,
            reason: Reason::Strongest,
        })
}

fn parse_prime(value: &str) -> Option<Target> {
    if let Ok(nth) = value.parse::<u32>() {
        return Some(NonZeroU32::new(nth).map_or(Target::Default, Target::NonDefault));
    }
    if let Some(bus) = value.strip_prefix(PCI_PREFIX) {
        return parse_bus(bus).map(Target::Bus);
    }
    parse_ids(value)
}

fn parse_bus(bus: &str) -> Option<PciAddress> {
    let mut fields = bus
        .split('_')
        .map(|field| u32::from_str_radix(field, 16).ok());
    let address = PciAddress {
        domain: fields.next()??,
        bus: fields.next()??,
        device: fields.next()??,
        function: fields.next()??,
    };
    fields.next().is_none().then_some(address)
}

fn parse_ids(value: &str) -> Option<Target> {
    let (vendor, device) = value.split_once(':')?;
    Some(Target::Ids {
        vendor: u32::from_str_radix(vendor, 16).ok()?,
        device: u32::from_str_radix(device, 16).ok()?,
    })
}

fn ignored<T>(name: &str, value: &str) -> Option<T> {
    tracing::warn!("ignoring {name}={value}: not a GPU selection");
    None
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Presenting => f.write_str("the compositor's GPU"),
            Reason::Strongest => f.write_str("the most capable GPU"),
            Reason::Selected(setting) => write!(f, "chosen by {setting}"),
            Reason::Unmatched(setting) => {
                write!(f, "{setting} matches no usable GPU, keeping the default")
            }
        }
    }
}
