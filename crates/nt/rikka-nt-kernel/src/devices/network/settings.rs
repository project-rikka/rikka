use std::ops::Range;

use rikka_nt_shared::Mutex;

use super::tables::{Module, Row};

#[derive(Debug)]
struct Setting {
    module: Module,
    table: u64,
    key: Vec<u8>,
    chosen: Vec<Option<u8>>,
}

#[derive(Debug, Default)]
pub(super) struct Settings(Mutex<Vec<Setting>>);

fn chosen_of(settable: &[u8]) -> Vec<Option<u8>> {
    const KEPT: u8 = 0xff;
    const NUMBERS: [Range<usize>; 2] = [0x14..0x80, 0xd8..0xdc];
    const KEPT_IF_ZERO: [Range<usize>; 3] = [0x20..0x2c, 0x78..0x7c, 0xd8..0xdc];
    let is_within = |ranges: &[Range<usize>], at| ranges.iter().any(|range| range.contains(&at));
    let mut chosen = Vec::with_capacity(settable.len());
    let mut rest = settable;
    while !rest.is_empty() {
        let at = chosen.len();
        let len = if is_within(&NUMBERS, at) {
            size_of::<u32>()
        } else {
            size_of::<u8>()
        };
        let kept = if is_within(&KEPT_IF_ZERO, at) {
            0
        } else {
            KEPT
        };
        let (field, after) = rest.split_at(len.min(rest.len()));
        let is_chosen = field.iter().any(|byte| *byte != kept);
        chosen.extend(field.iter().map(|byte| is_chosen.then_some(*byte)));
        rest = after;
    }
    chosen
}

impl Settings {
    pub(super) fn set(&self, module: Module, table: u64, key: Vec<u8>, settable: &[u8]) {
        let chosen = chosen_of(settable);
        let mut settings = self.0.lock();
        let known = settings.iter_mut().find(|setting| {
            setting.module == module && setting.table == table && setting.key == key
        });
        let Some(known) = known else {
            settings.push(Setting {
                module,
                table,
                key,
                chosen,
            });
            return;
        };
        let len = known.chosen.len().max(chosen.len());
        known.chosen.resize(len, None);
        for (before, now) in known.chosen.iter_mut().zip(chosen) {
            *before = now.or(*before);
        }
    }

    pub(super) fn apply(&self, module: Module, table: u64, rows: &mut [Row]) {
        let settings = self.0.lock();
        let own = settings
            .iter()
            .filter(|setting| setting.module == module && setting.table == table);
        for setting in own {
            let Some(row) = rows.iter_mut().find(|row| row.key == setting.key) else {
                continue;
            };
            for (byte, chosen) in row.settable.iter_mut().zip(&setting.chosen) {
                *byte = chosen.unwrap_or(*byte);
            }
        }
    }
}
