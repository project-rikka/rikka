//! Security descriptors and identifiers: the numbers they are made of, and the
//! language in which Windows writes them as text.

use self::authority::{AUTHENTICATION, BUILT_IN, CREATOR, MANDATORY, NT, PACKAGES, WORLD};

/// The revision of descriptors and identifiers.
pub const REVISION: u8 = 1;
/// The revision of lists whose entries name no types of objects.
pub const LIST_REVISION: u8 = 2;
/// What reading, writing, executing and everything mean for a file.
pub const FILE_RIGHTS: [u32; 4] = [0x0012_0089, 0x0012_0116, 0x0012_00a0, 0x001f_01ff];

/// Who issues identifiers, and what their first part may be.
pub mod authority {
    pub const WORLD: u8 = 1;
    pub const LOCAL: u8 = 2;
    pub const CREATOR: u8 = 3;
    pub const NT: u8 = 5;
    pub const PACKAGES: u8 = 15;
    pub const MANDATORY: u8 = 16;
    pub const AUTHENTICATION: u8 = 18;
    pub const PROCESS_TRUST: u8 = 19;
    pub const BUILT_IN: u32 = 32;
}

/// The flags of a descriptor.
pub mod control {
    pub const OWNER_BY_DEFAULT: u16 = 1;
    pub const GROUP_BY_DEFAULT: u16 = 2;
    pub const HAS_ACCESS_LIST: u16 = 4;
    pub const ACCESS_LIST_BY_DEFAULT: u16 = 8;
    pub const HAS_AUDIT_LIST: u16 = 0x10;
    pub const AUDIT_LIST_BY_DEFAULT: u16 = 0x20;
    pub const ACCESS_LIST_WANTS_INHERITANCE: u16 = 0x100;
    pub const AUDIT_LIST_WANTS_INHERITANCE: u16 = 0x200;
    pub const ACCESS_LIST_INHERITED: u16 = 0x400;
    pub const AUDIT_LIST_INHERITED: u16 = 0x800;
    pub const ACCESS_LIST_PROTECTED: u16 = 0x1000;
    pub const AUDIT_LIST_PROTECTED: u16 = 0x2000;
    pub const IS_RELATIVE: u16 = 0x8000;
}

/// What a text about security has wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mistake {
    /// A part that is none, or is there twice.
    Part,
    /// No identifier, or one this kernel does not know by its name.
    Identifier,
    /// A list of access that cannot be read.
    List,
}

const IDENTIFIERS: &[(&str, u8, &[u32])] = &[
    ("WD", WORLD, &[0]),
    ("CO", CREATOR, &[0]),
    ("CG", CREATOR, &[1]),
    ("OW", CREATOR, &[4]),
    ("NU", NT, &[2]),
    ("IU", NT, &[4]),
    ("SU", NT, &[6]),
    ("AN", NT, &[7]),
    ("ED", NT, &[9]),
    ("PS", NT, &[10]),
    ("AU", NT, &[11]),
    ("RC", NT, &[12]),
    ("SY", NT, &[18]),
    ("LS", NT, &[19]),
    ("NS", NT, &[20]),
    ("WR", NT, &[33]),
    ("BA", NT, &[BUILT_IN, 544]),
    ("BU", NT, &[BUILT_IN, 545]),
    ("BG", NT, &[BUILT_IN, 546]),
    ("PU", NT, &[BUILT_IN, 547]),
    ("AO", NT, &[BUILT_IN, 548]),
    ("SO", NT, &[BUILT_IN, 549]),
    ("PO", NT, &[BUILT_IN, 550]),
    ("BO", NT, &[BUILT_IN, 551]),
    ("RE", NT, &[BUILT_IN, 552]),
    ("RU", NT, &[BUILT_IN, 554]),
    ("RD", NT, &[BUILT_IN, 555]),
    ("NO", NT, &[BUILT_IN, 556]),
    ("MU", NT, &[BUILT_IN, 558]),
    ("LU", NT, &[BUILT_IN, 559]),
    ("IS", NT, &[BUILT_IN, 568]),
    ("CY", NT, &[BUILT_IN, 569]),
    ("ER", NT, &[BUILT_IN, 573]),
    ("CD", NT, &[BUILT_IN, 574]),
    ("RA", NT, &[BUILT_IN, 575]),
    ("ES", NT, &[BUILT_IN, 576]),
    ("MS", NT, &[BUILT_IN, 577]),
    ("HA", NT, &[BUILT_IN, 578]),
    ("AA", NT, &[BUILT_IN, 579]),
    ("RM", NT, &[BUILT_IN, 580]),
    ("UD", NT, &[84, 0, 0, 0, 0, 0]),
    ("AC", PACKAGES, &[2, 1]),
    ("LW", MANDATORY, &[0x1000]),
    ("ME", MANDATORY, &[0x2000]),
    ("MP", MANDATORY, &[0x2100]),
    ("HI", MANDATORY, &[0x3000]),
    ("SI", MANDATORY, &[0x4000]),
    ("AS", AUTHENTICATION, &[1]),
    ("SS", AUTHENTICATION, &[2]),
];

const KINDS: &[(&str, u32)] = &[
    ("AU", 2),
    ("AL", 3),
    ("A", 0),
    ("D", 1),
    ("ML", 0x11),
    ("SP", 0x13),
    ("TL", 0x14),
];

const INHERITANCE: &[(&str, u32)] = &[
    ("OI", 1),
    ("CI", 2),
    ("NP", 4),
    ("IO", 8),
    ("ID", 0x10),
    ("CR", 0x20),
    ("SA", 0x40),
    ("FA", 0x80),
];

const RIGHTS: &[(&str, u32)] = &[
    ("GA", 0x1000_0000),
    ("GX", 0x2000_0000),
    ("GW", 0x4000_0000),
    ("GR", 0x8000_0000),
    ("SD", 0x1_0000),
    ("RC", 0x2_0000),
    ("WD", 0x4_0000),
    ("WO", 0x8_0000),
    ("CC", 1),
    ("DC", 2),
    ("LC", 4),
    ("SW", 8),
    ("RP", 0x10),
    ("WP", 0x20),
    ("DT", 0x40),
    ("LO", 0x80),
    ("CR", 0x100),
    ("FR", FILE_RIGHTS[0]),
    ("FW", FILE_RIGHTS[1]),
    ("FX", FILE_RIGHTS[2]),
    ("FA", FILE_RIGHTS[3]),
    ("KA", 0x000f_003f),
    ("KR", 0x0002_0019),
    ("KW", 0x0002_0006),
    ("KX", 0x0002_0019),
    ("NW", 1),
    ("NR", 2),
    ("NX", 4),
];

struct Place {
    at: usize,
    has: u16,
    flags: [(&'static str, u16); 3],
}

const OWNER_AT: usize = 4;
const GROUP_AT: usize = 8;
const HEADER_LEN: usize = 20;
const CONTROL_AT: usize = 2;

const AUDIT_LIST: Place = Place {
    at: 12,
    has: control::HAS_AUDIT_LIST,
    flags: [
        ("AR", control::AUDIT_LIST_WANTS_INHERITANCE),
        ("AI", control::AUDIT_LIST_INHERITED),
        ("P", control::AUDIT_LIST_PROTECTED),
    ],
};
const ACCESS_LIST: Place = Place {
    at: 16,
    has: control::HAS_ACCESS_LIST,
    flags: [
        ("AR", control::ACCESS_LIST_WANTS_INHERITANCE),
        ("AI", control::ACCESS_LIST_INHERITED),
        ("P", control::ACCESS_LIST_PROTECTED),
    ],
};

struct Sheet<'a> {
    bytes: &'a mut [u8],
    len: usize,
}

impl Sheet<'_> {
    fn set(&mut self, at: usize, bytes: &[u8]) {
        if let Some(place) = self.bytes.get_mut(at..at + bytes.len()) {
            place.copy_from_slice(bytes);
        }
    }

    fn add(&mut self, bytes: &[u8]) -> usize {
        let at = self.len;
        self.set(at, bytes);
        self.len += bytes.len();
        at
    }
}

struct Reader<'a> {
    rest: &'a [u16],
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<u8> {
        while let [letter, rest @ ..] = self.rest
            && *letter == u16::from(b' ')
        {
            self.rest = rest;
        }
        let letter = *self.rest.first()?;
        Some(u8::try_from(letter).unwrap_or(0).to_ascii_uppercase())
    }

    fn advance(&mut self) {
        self.rest = self.rest.get(1..).unwrap_or_default();
    }

    fn take(&mut self, text: &str) -> bool {
        let before = self.rest;
        for letter in text.bytes() {
            if self.peek() != Some(letter) {
                self.rest = before;
                return false;
            }
            self.advance();
        }
        true
    }

    fn expect(&mut self, text: &str, mistake: Mistake) -> Result<(), Mistake> {
        if self.take(text) {
            Ok(())
        } else {
            Err(mistake)
        }
    }

    fn take_one<T: Copy>(&mut self, known: &[(&str, T)]) -> Option<T> {
        known
            .iter()
            .find(|(name, _)| self.take(name))
            .map(|&(_, value)| value)
    }

    fn number<T: TryFrom<u64>>(&mut self) -> Option<T> {
        let radix = if self.take("0X") { 16 } else { 10 };
        let mut number = None;
        while let Some(digit) = self
            .peek()
            .and_then(|letter| char::from(letter).to_digit(radix))
        {
            let before: u64 = number.unwrap_or(0);
            number = Some(
                before
                    .checked_mul(radix.into())?
                    .checked_add(digit.into())?,
            );
            self.advance();
        }
        T::try_from(number?).ok()
    }

    fn flags(&mut self, known: &[(&str, u32)]) -> Result<u32, Mistake> {
        let mut flags = 0;
        while self.peek() != Some(b';') {
            flags |= self.take_one(known).ok_or(Mistake::List)?;
        }
        Ok(flags)
    }

    fn rights(&mut self) -> Result<u32, Mistake> {
        match self.peek() {
            Some(b'0'..=b'9') => self.number().ok_or(Mistake::List),
            _ => self.flags(RIGHTS),
        }
    }
}

fn write_identifier(reader: &mut Reader<'_>, sheet: &mut Sheet<'_>) -> Result<usize, Mistake> {
    const MOST_PARTS: u8 = 15;
    const COUNT_AT: usize = 1;
    const AUTHORITY_AT: usize = 2;
    if !reader.take("S-1-") {
        let (_, authority, parts) = IDENTIFIERS
            .iter()
            .find(|(name, ..)| reader.take(name))
            .ok_or(Mistake::Identifier)?;
        let at = sheet.add(&[REVISION, parts.len() as u8, 0, 0, 0, 0, 0, *authority]);
        for part in *parts {
            sheet.add(&part.to_le_bytes());
        }
        return Ok(at);
    }
    let authority: u64 = reader.number().ok_or(Mistake::Identifier)?;
    let [0, 0, authority @ ..] = authority.to_be_bytes() else {
        return Err(Mistake::Identifier);
    };
    let at = sheet.add(&[REVISION, 0]);
    sheet.set(at + AUTHORITY_AT, &authority);
    sheet.len += authority.len();
    let mut count = 0;
    while reader.take("-") {
        let part: u32 = reader.number().ok_or(Mistake::Identifier)?;
        if count == MOST_PARTS {
            return Err(Mistake::Identifier);
        }
        sheet.add(&part.to_le_bytes());
        count += 1;
    }
    sheet.set(at + COUNT_AT, &[count]);
    Ok(at)
}

fn write_entry(reader: &mut Reader<'_>, sheet: &mut Sheet<'_>) -> Result<(), Mistake> {
    const LEN_AT: usize = 2;
    let kind = reader.take_one(KINDS).ok_or(Mistake::List)?;
    reader.expect(";", Mistake::List)?;
    let inheritance = reader.flags(INHERITANCE)?;
    reader.expect(";", Mistake::List)?;
    let rights = reader.rights()?;
    reader.expect(";;;", Mistake::List)?;
    let at = sheet.add(&[kind as u8, inheritance as u8, 0, 0]);
    sheet.add(&rights.to_le_bytes());
    write_identifier(reader, sheet)?;
    reader.expect(")", Mistake::List)?;
    let len = (sheet.len - at) as u16;
    sheet.set(at + LEN_AT, &len.to_le_bytes());
    Ok(())
}

fn write_list(
    reader: &mut Reader<'_>,
    sheet: &mut Sheet<'_>,
    place: &Place,
) -> Result<u16, Mistake> {
    const LEN_AT: usize = 2;
    const COUNT_AT: usize = 4;
    let mut control = place.has;
    loop {
        if reader.take("NO_ACCESS_CONTROL") {
            return Ok(control);
        }
        let Some(flag) = reader.take_one(&place.flags) else {
            break;
        };
        control |= flag;
    }
    let at = sheet.add(&[LIST_REVISION, 0, 0, 0, 0, 0, 0, 0]);
    let mut count = 0_u16;
    while reader.take("(") {
        write_entry(reader, sheet)?;
        count += 1;
    }
    let len = u16::try_from(sheet.len - at).map_err(|_| Mistake::List)?;
    sheet.set(at + LEN_AT, &len.to_le_bytes());
    sheet.set(at + COUNT_AT, &count.to_le_bytes());
    sheet.set(place.at, &(at as u32).to_le_bytes());
    Ok(control)
}

/// Writes the security descriptor that `text` tells in Microsoft's language for
/// them as one block, and returns how long it is.
///
/// What does not fit into `to` is left out, so an empty `to` measures.
///
/// # Errors
///
/// Fails when the text is wrong, tells of conditions or object types, or names
/// an identifier that depends on the computer or its domain.
pub fn write_descriptor(text: &[u16], to: &mut [u8]) -> Result<usize, Mistake> {
    let mut reader = Reader { rest: text };
    let mut sheet = Sheet { bytes: to, len: 0 };
    sheet.add(&[0; HEADER_LEN]);
    sheet.set(0, &[REVISION]);
    let mut control = control::IS_RELATIVE;
    let mut seen = 0_u32;
    while reader.peek().is_some() {
        let parts = [("O:", 0), ("G:", 1), ("D:", 2), ("S:", 3)];
        let part = reader.take_one(&parts).ok_or(Mistake::Part)?;
        if seen & 1 << part != 0 {
            return Err(Mistake::Part);
        }
        seen |= 1 << part;
        match part {
            2 => control |= write_list(&mut reader, &mut sheet, &ACCESS_LIST)?,
            3 => control |= write_list(&mut reader, &mut sheet, &AUDIT_LIST)?,
            _ => {
                let at = write_identifier(&mut reader, &mut sheet)? as u32;
                let place = [OWNER_AT, GROUP_AT][part];
                sheet.set(place, &at.to_le_bytes());
            }
        }
    }
    sheet.set(CONTROL_AT, &control.to_le_bytes());
    Ok(sheet.len)
}

/// Writes the security identifier that `text` tells, by its number or its two
/// letters, and returns how long it is.
///
/// What does not fit into `to` is left out, so an empty `to` measures.
///
/// # Errors
///
/// Fails when the text tells none, more than one, or one that depends on the
/// computer or its domain.
pub fn write_sid(text: &[u16], to: &mut [u8]) -> Result<usize, Mistake> {
    let mut reader = Reader { rest: text };
    let mut sheet = Sheet { bytes: to, len: 0 };
    write_identifier(&mut reader, &mut sheet)?;
    match reader.peek() {
        None => Ok(sheet.len),
        Some(_) => Err(Mistake::Identifier),
    }
}
