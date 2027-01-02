use std::sync::Arc;

use rikka_nt_abi::NtStatus;

use crate::cpu::User;
use crate::registry::Key;
use crate::services::Fields;
use crate::services::arguments::Reply;
use crate::session::Session;

pub(crate) const CHANGE_STAMP: u64 = 1;

const OVERRIDES: &str =
    "\\Registry\\Machine\\SYSTEM\\CurrentControlSet\\Control\\FeatureManagement\\Overrides";

#[derive(Clone, Copy, Debug)]
struct Configuration {
    priority: u32,
    state: u32,
    variant: u32,
    payload_kind: u32,
    payload: u32,
}

const SET_BY_USER: u32 = 8;
const DISABLED: u32 = 1;
const ENABLED: u32 = 2;

const SIGN_IN_WITH_WEBVIEW2: u32 = 0x0354_94f6;

const CHOSEN: [(u32, u32); 6] = [
    (SIGN_IN_WITH_WEBVIEW2, ENABLED),
    (0x0345_d36a, ENABLED),
    (0x0362_77b9, ENABLED),
    (0x02e3_0a37, ENABLED),
    (0x02f2_9a04, ENABLED),
    (0x03aa_760f, DISABLED),
];

impl Configuration {
    fn chosen(feature: u32) -> Option<Self> {
        let (_, state) = CHOSEN.into_iter().find(|(known, _)| *known == feature)?;
        Some(Self {
            priority: SET_BY_USER,
            state,
            variant: 0,
            payload_kind: 0,
            payload: 0,
        })
    }

    fn stored(priority: u32, key: &Key) -> Option<Self> {
        let number = |name: &str| key.value(name).and_then(|value| value.number());
        Some(Self {
            priority,
            state: number("EnabledState")?,
            variant: number("Variant").unwrap_or_default(),
            payload_kind: number("VariantPayloadKind").unwrap_or_default(),
            payload: number("VariantPayload").unwrap_or_default(),
        })
    }

    fn of(feature: u32) -> Result<Option<Self>, NtStatus> {
        let name = key_name(feature);
        let overrides = match Session::current().registry.open(None, OVERRIDES) {
            Err(NtStatus::OBJECT_NAME_NOT_FOUND) => return Ok(Self::chosen(feature)),
            overrides => overrides?,
        };
        let mut best = Self::chosen(feature);
        for folder in overrides.subkey_names()?.iter() {
            let Ok(priority) = folder.parse() else {
                continue;
            };
            let folder = overrides.subkey(folder)?;
            let key = folder.map(|folder: Arc<Key>| folder.subkey(&name));
            let stored = key.transpose()?.flatten();
            let stored = stored.and_then(|key| Self::stored(priority, &key));
            best = best
                .into_iter()
                .chain(stored)
                .max_by_key(|found| found.priority);
        }
        Ok(best)
    }

    fn flags(self) -> u32 {
        const STATE_AT: u32 = 4;
        const VARIANT_AT: u32 = 8;
        const PAYLOAD_KIND_AT: u32 = 14;
        self.priority & 0xf
            | (self.state & 0x3) << STATE_AT
            | (self.variant & 0x3f) << VARIANT_AT
            | (self.payload_kind & 0x3) << PAYLOAD_KIND_AT
    }
}

fn key_name(feature: u32) -> String {
    const MASKS: [u32; 3] = [0x7416_1a4e, 0x8fb2_3d4f, 0x833e_a8ff];
    let swapped = (feature ^ MASKS[0]).swap_bytes();
    let hidden = (swapped ^ MASKS[1]).rotate_left(1) ^ MASKS[2];
    hidden.to_string()
}

pub(super) fn query(
    from: User<u32>,
    from_len: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    const FEATURE_AT: usize = 1;
    if from_len < 8 {
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    let feature = from.at(FEATURE_AT).read()?;
    let configuration = Configuration::of(feature)?;
    let fields = Fields::default().word(CHANGE_STAMP);
    let fields = match configuration {
        Some(known) => fields
            .half(feature)
            .half(known.flags())
            .half(known.payload)
            .half(0),
        None => fields.word(0).word(0),
    };
    fields.reply(to, len, returned)?;
    if configuration.is_some() {
        Ok(NtStatus::SUCCESS)
    } else {
        Err(NtStatus::NOT_FOUND)
    }
}
