use std::arch::x86_64::__cpuid;
use std::fs;
use std::sync::LazyLock;

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::Private;

use super::property::{Value, kind};
use crate::environment::VARIABLES_OF_MACHINE;
use crate::power::Speed;
use crate::processor::abilities;
use crate::registry::Registry;
use crate::topology::Topology;

const DESCRIPTION: &str = "\\REGISTRY\\MACHINE\\HARDWARE\\DESCRIPTION\\System";

pub(crate) fn fact(name: &str) -> String {
    let text = fs::read_to_string(format!("/sys/class/dmi/id/{name}")).unwrap_or_default();
    let text = text.trim();
    if text.is_empty() {
        "To Be Filled By O.E.M.".to_owned()
    } else {
        text.to_owned()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Processor {
    pub(crate) name: String,
    pub(crate) maker: String,
    pub(crate) family: u32,
    pub(crate) model: u32,
    pub(crate) stepping: u32,
}

impl Processor {
    pub(crate) fn current() -> &'static Self {
        static CURRENT: LazyLock<Processor> = LazyLock::new(|| {
            let _private = Private::enter();
            Processor::ask()
        });
        &CURRENT
    }

    fn ask() -> Self {
        let [maker, signature] = [0, 1].map(__cpuid);
        let version = signature.eax;
        let family = version >> 8 & 0xf;
        let is_extended = family == 0xf;
        let maker = [maker.ebx, maker.edx, maker.ecx].map(u32::to_le_bytes);
        let name = [0x8000_0002, 0x8000_0003, 0x8000_0004].map(|leaf| {
            let part = __cpuid(leaf);
            [part.eax, part.ebx, part.ecx, part.edx].map(u32::to_le_bytes)
        });
        let text = |bytes: &[u8]| {
            let text = String::from_utf8_lossy(bytes);
            text.trim_matches(['\0', ' ']).to_owned()
        };
        Self {
            name: text(name.as_flattened().as_flattened()),
            maker: text(maker.as_flattened()),
            family: if is_extended {
                family + (version >> 20 & 0xff)
            } else {
                family
            },
            model: version >> 4 & 0xf | version >> 12 & 0xf0,
            stepping: version & 0xf,
        }
    }

    pub(crate) fn revision(&self) -> u32 {
        self.model << 8 | self.stepping
    }

    pub(crate) fn identifier(&self) -> String {
        let kind = match self.maker.as_str() {
            "GenuineIntel" => "Intel64",
            _ => "AMD64",
        };
        let Self {
            family,
            model,
            stepping,
            ..
        } = self;
        format!("{kind} Family {family} Model {model} Stepping {stepping}")
    }

    pub(crate) fn variables(&self) -> [(&'static str, String); 5] {
        let count = Topology::current().processor_count();
        let identifier = format!("{}, {}", self.identifier(), self.maker);
        [
            ("NUMBER_OF_PROCESSORS", count.to_string()),
            ("PROCESSOR_ARCHITECTURE", "AMD64".to_owned()),
            ("PROCESSOR_IDENTIFIER", identifier),
            ("PROCESSOR_LEVEL", self.family.to_string()),
            ("PROCESSOR_REVISION", format!("{:04x}", self.revision())),
        ]
    }
}

pub(super) fn describe(registry: &Registry) -> Result<(), NtStatus> {
    let put = |path: &str, values: Vec<(&str, Value)>| {
        let key = registry.ensure(path)?;
        for (name, value) in values {
            let (kind, data) = value.in_registry();
            key.set_value(name.to_owned(), kind, data);
        }
        Ok::<_, NtStatus>(())
    };
    let version = format!("{} - {}", fact("bios_vendor"), fact("bios_version"));
    put(
        DESCRIPTION,
        vec![
            ("Identifier", Value::text("AT/AT COMPATIBLE")),
            ("SystemBiosVersion", Value::texts([version])),
        ],
    )?;
    let facts = [
        ("BIOSVendor", "bios_vendor"),
        ("BIOSVersion", "bios_version"),
        ("BIOSReleaseDate", "bios_date"),
        ("BaseBoardManufacturer", "board_vendor"),
        ("BaseBoardProduct", "board_name"),
        ("BaseBoardVersion", "board_version"),
        ("SystemManufacturer", "sys_vendor"),
        ("SystemProductName", "product_name"),
        ("SystemFamily", "product_family"),
        ("SystemSKU", "product_sku"),
        ("SystemVersion", "product_version"),
    ];
    let facts = facts.map(|(name, file)| (name, Value::text(fact(file))));
    put(&format!("{DESCRIPTION}\\BIOS"), facts.to_vec())?;

    const NO_RESOURCES: [u8; 16] = [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let processor = Processor::current();
    let variables = processor.variables();
    let variables = variables.map(|(name, value)| (name, Value::text(value)));
    put(VARIABLES_OF_MACHINE, variables.to_vec())?;
    for (number, host) in Topology::current().hosts().iter().enumerate() {
        put(
            &format!("{DESCRIPTION}\\CentralProcessor\\{number}"),
            vec![
                ("ProcessorNameString", Value::text(&processor.name)),
                ("VendorIdentifier", Value::text(&processor.maker)),
                ("Identifier", Value::text(processor.identifier())),
                ("~MHz", Value::Number(Speed::of(*host).highest)),
                ("FeatureSet", Value::Number(abilities().kernel() as u32)),
                (
                    "Component Information",
                    Value::Raw(kind::BYTES, vec![0; 16]),
                ),
                (
                    "Configuration Data",
                    Value::Raw(kind::BYTES, NO_RESOURCES.to_vec()),
                ),
            ],
        )?;
    }
    Ok(())
}
