//! Protected processes: what other processes may do to them, and how far their
//! code has to be trusted.

use rikka_nt_signature::SigningLevel;

/// How much a process is shielded from others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    Light,
    Full,
}

/// On whose behalf a process is protected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signer {
    Authenticode,
    CodeGeneration,
    Antimalware,
    Authority,
    Windows,
    WindowsCore,
    WindowsSystem,
}

impl Signer {
    const ALL: [Self; 7] = [
        Self::Authenticode,
        Self::CodeGeneration,
        Self::Antimalware,
        Self::Authority,
        Self::Windows,
        Self::WindowsCore,
        Self::WindowsSystem,
    ];

    fn number(self) -> u8 {
        match self {
            Self::Authenticode => 1,
            Self::CodeGeneration => 2,
            Self::Antimalware => 3,
            Self::Authority => 4,
            Self::Windows => 5,
            Self::WindowsCore => 6,
            Self::WindowsSystem => 7,
        }
    }

    fn commands(self, other: Self) -> bool {
        match self {
            Self::Authenticode | Self::CodeGeneration | Self::Antimalware | Self::Authority => {
                self == other
            }
            Self::Windows => !matches!(other, Self::WindowsCore | Self::WindowsSystem),
            Self::WindowsCore => other != Self::WindowsSystem,
            Self::WindowsSystem => true,
        }
    }

    fn lets_others_end_it(self) -> bool {
        matches!(
            self,
            Self::Authenticode | Self::CodeGeneration | Self::Windows
        )
    }
}

/// The protection of a process, which a byte stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protection {
    pub strength: Strength,
    pub signer: Signer,
}

/// How far what a process does is trusted, which labels of objects ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trust {
    strength: u32,
    level: u32,
}

impl Trust {
    /// The one two parts of an account stand for.
    #[must_use]
    pub fn from_parts([strength, level]: [u32; 2]) -> Self {
        Self { strength, level }
    }

    #[must_use]
    pub fn to_parts(self) -> [u32; 2] {
        [self.strength, self.level]
    }

    /// Whether it is enough where `needed` is asked for.
    #[must_use]
    pub fn reaches(self, needed: Self) -> bool {
        self.strength >= needed.strength && self.level >= needed.level
    }
}

/// Rights to a protected process and its threads others do not get.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Withheld {
    pub process: u32,
    pub thread: u32,
}

const SIGNER_SHIFT: u32 = 4;
const LIGHT: u8 = 1;
const FULL: u8 = 2;

impl Protection {
    /// The one `byte` stands for, unless it means none at all.
    #[must_use]
    pub fn from_byte(byte: u8) -> Option<Self> {
        const STRENGTH: u8 = 0b111;
        let strength = match byte & STRENGTH {
            LIGHT => Strength::Light,
            FULL => Strength::Full,
            _ => return None,
        };
        let number = byte >> SIGNER_SHIFT;
        let mut signers = Signer::ALL.into_iter();
        let signer = signers.find(|signer| signer.number() == number)?;
        Some(Self { strength, signer })
    }

    #[must_use]
    pub fn to_byte(self) -> u8 {
        let strength = match self.strength {
            Strength::Light => LIGHT,
            Strength::Full => FULL,
        };
        strength | self.signer.number() << SIGNER_SHIFT
    }

    /// What a process with the protection `asker` does not get.
    #[must_use]
    pub fn withheld_from(self, asker: Option<Self>) -> Withheld {
        const PROCESS: u32 = 0xf_c7fe;
        const THREAD: u32 = 0xf_e3fd;
        const ENDING_PROCESS: u32 = 1;
        const ENDING_THREAD: u32 = 2;
        let is_commanded = asker.is_some_and(|asker| {
            asker.strength >= self.strength && asker.signer.commands(self.signer)
        });
        if is_commanded {
            Withheld::default()
        } else if self.signer.lets_others_end_it() {
            Withheld {
                process: PROCESS,
                thread: THREAD,
            }
        } else {
            Withheld {
                process: PROCESS | ENDING_PROCESS,
                thread: THREAD | ENDING_THREAD,
            }
        }
    }

    /// How far a process with it is trusted.
    #[must_use]
    pub fn trust(self) -> Trust {
        let strength = match self.strength {
            Strength::Light => 0x200,
            Strength::Full => 0x400,
        };
        let level = match self.signer {
            Signer::Authenticode | Signer::CodeGeneration | Signer::Authority => 0x400,
            Signer::Antimalware => 0x600,
            Signer::Windows => 0x1000,
            Signer::WindowsCore | Signer::WindowsSystem => 0x2000,
        };
        Trust { strength, level }
    }

    /// How far the program has to be trusted.
    #[must_use]
    pub fn level_of_program(self) -> SigningLevel {
        match self.signer {
            Signer::WindowsCore | Signer::WindowsSystem => SigningLevel::WindowsCore,
            Signer::Windows | Signer::Authority => SigningLevel::Windows,
            Signer::Antimalware | Signer::CodeGeneration => SigningLevel::Microsoft,
            Signer::Authenticode => SigningLevel::Authenticode,
        }
    }

    /// How far each library it loads has to be trusted.
    #[must_use]
    pub fn level_of_libraries(self) -> SigningLevel {
        match self.signer {
            Signer::WindowsCore | Signer::WindowsSystem | Signer::Windows => SigningLevel::Windows,
            Signer::Authority | Signer::Antimalware | Signer::CodeGeneration => {
                SigningLevel::Microsoft
            }
            Signer::Authenticode => SigningLevel::Authenticode,
        }
    }
}
