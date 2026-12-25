const SLOT_COUNT: usize = 1024;
const VACANT: u8 = u8::MAX;

static SLOTS: [u8; SLOT_COUNT] = slots();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Traits(u16);

impl Traits {
    pub(crate) const VOID: Traits = Traits(1 << 0);
    pub(crate) const SPECIAL: Traits = Traits(1 << 1);
    pub(crate) const CLOSES_PARAGRAPH: Traits = Traits(1 << 2);
    pub(crate) const SCOPE: Traits = Traits(1 << 3);
    pub(crate) const TABLE_SCOPE: Traits = Traits(1 << 4);
    pub(crate) const TABLE_PART: Traits = Traits(1 << 5);
    pub(crate) const ROW_GROUP: Traits = Traits(1 << 6);
    pub(crate) const HEADING: Traits = Traits(1 << 7);
    pub(crate) const FOREIGN: Traits = Traits(1 << 8);
    pub(crate) const ITEM_OPENER: Traits = Traits(1 << 9);
    pub(crate) const SKIPPED: Traits = Traits(1 << 10);
    pub(crate) const BLOCK: Traits = Traits(1 << 11);

    const fn and(self, other: Traits) -> Traits {
        Traits(self.0 | other.0)
    }

    pub(crate) fn of(name: &str) -> Traits {
        let bytes = name.as_bytes();
        let mut slot = slot(bytes);
        loop {
            match SLOTS[slot] {
                VACANT => return Traits::default(),
                index => {
                    let (known, traits) = KNOWN[index as usize];
                    if known.as_bytes() == bytes {
                        return traits;
                    }
                }
            }
            slot = (slot + 1) % SLOT_COUNT;
        }
    }

    pub(crate) const fn has(self, wanted: Traits) -> bool {
        self.0 & wanted.0 != 0
    }
}

const KNOWN: [(&str, Traits); 93] = [
    (
        "address",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::ITEM_OPENER)
            .and(Traits::BLOCK),
    ),
    (
        "applet",
        Traits::SPECIAL.and(Traits::SCOPE).and(Traits::SKIPPED),
    ),
    (
        "area",
        Traits::VOID.and(Traits::SPECIAL).and(Traits::SKIPPED),
    ),
    (
        "article",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "aside",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("audio", Traits::SKIPPED),
    (
        "base",
        Traits::VOID.and(Traits::SPECIAL).and(Traits::SKIPPED),
    ),
    ("basefont", Traits::VOID),
    (
        "blockquote",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("body", Traits::SPECIAL.and(Traits::BLOCK)),
    ("br", Traits::VOID.and(Traits::SPECIAL)),
    ("button", Traits::SPECIAL),
    ("canvas", Traits::SKIPPED),
    (
        "caption",
        Traits::SPECIAL
            .and(Traits::SCOPE)
            .and(Traits::TABLE_PART)
            .and(Traits::BLOCK),
    ),
    (
        "center",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("col", Traits::VOID.and(Traits::SPECIAL)),
    ("colgroup", Traits::SPECIAL),
    ("datalist", Traits::SKIPPED),
    (
        "dd",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "details",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "dialog",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "dir",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "div",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::ITEM_OPENER)
            .and(Traits::BLOCK),
    ),
    (
        "dl",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "dt",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "embed",
        Traits::VOID.and(Traits::SPECIAL).and(Traits::SKIPPED),
    ),
    (
        "fieldset",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "figcaption",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "figure",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "footer",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "form",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("frame", Traits::SKIPPED),
    ("frameset", Traits::SKIPPED),
    (
        "h1",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::HEADING),
    ),
    (
        "h2",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::HEADING),
    ),
    (
        "h3",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::HEADING),
    ),
    (
        "h4",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::HEADING),
    ),
    (
        "h5",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::HEADING),
    ),
    (
        "h6",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::HEADING),
    ),
    ("head", Traits::SPECIAL.and(Traits::SKIPPED)),
    (
        "header",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "hgroup",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "hr",
        Traits::VOID
            .and(Traits::SPECIAL)
            .and(Traits::CLOSES_PARAGRAPH),
    ),
    ("html", Traits::SPECIAL.and(Traits::BLOCK)),
    ("iframe", Traits::SPECIAL.and(Traits::SKIPPED)),
    ("img", Traits::VOID.and(Traits::SPECIAL)),
    (
        "input",
        Traits::VOID.and(Traits::SPECIAL).and(Traits::SKIPPED),
    ),
    ("keygen", Traits::VOID),
    ("legend", Traits::BLOCK),
    (
        "li",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "link",
        Traits::VOID.and(Traits::SPECIAL).and(Traits::SKIPPED),
    ),
    ("listing", Traits::SPECIAL.and(Traits::CLOSES_PARAGRAPH)),
    (
        "main",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("map", Traits::SKIPPED),
    ("marquee", Traits::SPECIAL.and(Traits::SCOPE)),
    ("math", Traits::FOREIGN.and(Traits::SKIPPED)),
    (
        "menu",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    (
        "meta",
        Traits::VOID.and(Traits::SPECIAL).and(Traits::SKIPPED),
    ),
    (
        "nav",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("noembed", Traits::SPECIAL.and(Traits::SKIPPED)),
    ("noframes", Traits::SPECIAL.and(Traits::SKIPPED)),
    ("noscript", Traits::SPECIAL.and(Traits::SKIPPED)),
    (
        "object",
        Traits::SPECIAL.and(Traits::SCOPE).and(Traits::SKIPPED),
    ),
    (
        "ol",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("optgroup", Traits::SKIPPED),
    ("option", Traits::SKIPPED),
    (
        "p",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::ITEM_OPENER)
            .and(Traits::BLOCK),
    ),
    (
        "param",
        Traits::VOID.and(Traits::SPECIAL).and(Traits::SKIPPED),
    ),
    ("plaintext", Traits::SPECIAL),
    ("pre", Traits::SPECIAL.and(Traits::CLOSES_PARAGRAPH)),
    ("script", Traits::SPECIAL.and(Traits::SKIPPED)),
    ("search", Traits::SPECIAL.and(Traits::BLOCK)),
    (
        "section",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("select", Traits::SPECIAL.and(Traits::SKIPPED)),
    (
        "source",
        Traits::VOID.and(Traits::SPECIAL).and(Traits::SKIPPED),
    ),
    ("style", Traits::SPECIAL.and(Traits::SKIPPED)),
    (
        "summary",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("svg", Traits::FOREIGN.and(Traits::SKIPPED)),
    (
        "table",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::SCOPE)
            .and(Traits::TABLE_SCOPE)
            .and(Traits::TABLE_PART),
    ),
    (
        "tbody",
        Traits::SPECIAL
            .and(Traits::TABLE_PART)
            .and(Traits::ROW_GROUP)
            .and(Traits::BLOCK),
    ),
    (
        "td",
        Traits::SPECIAL
            .and(Traits::SCOPE)
            .and(Traits::TABLE_PART)
            .and(Traits::BLOCK),
    ),
    (
        "template",
        Traits::SPECIAL
            .and(Traits::SCOPE)
            .and(Traits::TABLE_SCOPE)
            .and(Traits::SKIPPED),
    ),
    ("textarea", Traits::SPECIAL.and(Traits::SKIPPED)),
    (
        "tfoot",
        Traits::SPECIAL
            .and(Traits::TABLE_PART)
            .and(Traits::ROW_GROUP)
            .and(Traits::BLOCK),
    ),
    (
        "th",
        Traits::SPECIAL
            .and(Traits::SCOPE)
            .and(Traits::TABLE_PART)
            .and(Traits::BLOCK),
    ),
    (
        "thead",
        Traits::SPECIAL
            .and(Traits::TABLE_PART)
            .and(Traits::ROW_GROUP)
            .and(Traits::BLOCK),
    ),
    ("title", Traits::SPECIAL.and(Traits::SKIPPED)),
    (
        "tr",
        Traits::SPECIAL.and(Traits::TABLE_PART).and(Traits::BLOCK),
    ),
    (
        "track",
        Traits::VOID.and(Traits::SPECIAL).and(Traits::SKIPPED),
    ),
    (
        "ul",
        Traits::SPECIAL
            .and(Traits::CLOSES_PARAGRAPH)
            .and(Traits::BLOCK),
    ),
    ("video", Traits::SKIPPED),
    ("wbr", Traits::VOID.and(Traits::SPECIAL)),
    ("xmp", Traits::SPECIAL.and(Traits::CLOSES_PARAGRAPH)),
];

const fn slot(name: &[u8]) -> usize {
    match name {
        [] => 0,
        [first, .., before, last] => {
            (name.len() * 131 + *first as usize * 31 + *before as usize * 7 + *last as usize * 57)
                % SLOT_COUNT
        }
        [first, ..] => (*first as usize * 31 + name[name.len() - 1] as usize) % SLOT_COUNT,
    }
}

const fn slots() -> [u8; SLOT_COUNT] {
    let mut slots = [VACANT; SLOT_COUNT];
    let mut index = 0;
    while index < KNOWN.len() {
        let mut at = slot(KNOWN[index].0.as_bytes());
        while slots[at] != VACANT {
            at = (at + 1) % SLOT_COUNT;
        }
        slots[at] = index as u8;
        index += 1;
    }
    slots
}
