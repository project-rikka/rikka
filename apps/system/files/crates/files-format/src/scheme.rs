use crate::units::TIB;

const MBR_SECTORS: u64 = 1 << 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scheme {
    Mbr,
    Gpt,
}

impl Scheme {
    pub const ALL: [Scheme; 2] = [Scheme::Mbr, Scheme::Gpt];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Scheme::Mbr => "MBR",
            Scheme::Gpt => "GPT",
        }
    }

    #[must_use]
    pub const fn udisks_type(self) -> &'static str {
        match self {
            Scheme::Mbr => "dos",
            Scheme::Gpt => "gpt",
        }
    }

    #[must_use]
    pub fn fits(self, size: u64, sector: u32) -> bool {
        match self {
            Scheme::Mbr => size <= MBR_SECTORS * u64::from(sector.max(512)),
            Scheme::Gpt => true,
        }
    }

    #[must_use]
    pub fn suggested(size: u64, sector: u32) -> Scheme {
        if size <= 2 * TIB && Scheme::Mbr.fits(size, sector) {
            Scheme::Mbr
        } else {
            Scheme::Gpt
        }
    }
}
