#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ItemFlags(i64);

impl ItemFlags {
    const SKIP_HEALTH_CHECK: i64 = 1 << 0;
    const HAS_ATTACHMENTS: i64 = 1 << 3;

    #[must_use]
    pub fn new(bits: i64) -> ItemFlags {
        ItemFlags(bits)
    }

    #[must_use]
    pub fn bits(self) -> i64 {
        self.0
    }

    #[must_use]
    pub fn skips_health_check(self) -> bool {
        self.contains_any(ItemFlags::SKIP_HEALTH_CHECK)
    }

    #[must_use]
    pub fn has_attachments(self) -> bool {
        self.contains_any(ItemFlags::HAS_ATTACHMENTS)
    }

    fn contains_any(self, bits: i64) -> bool {
        self.0 & bits != 0
    }
}
