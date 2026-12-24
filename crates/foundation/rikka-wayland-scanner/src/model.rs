#[derive(Debug)]
pub struct Protocol {
    pub interfaces: Vec<Interface>,
}

#[derive(Debug)]
pub struct Interface {
    pub name: String,
    pub version: u32,
    pub frozen: bool,
    pub requests: Vec<Message>,
    pub events: Vec<Message>,
    pub enums: Vec<Enum>,
}

/// A request or an event; its place in the interface's list is its opcode.
#[derive(Debug)]
pub struct Message {
    pub name: String,
    pub since: u32,
    pub destructor: bool,
    pub args: Vec<Arg>,
}

#[derive(Debug)]
pub struct Arg {
    pub name: String,
    pub kind: ArgKind,
    pub interface: Option<String>,
    pub nullable: bool,
    /// The enum its value is of, as `<interface>.<enum>` or as the name of one beside it.
    pub enumeration: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgKind {
    Int,
    Uint,
    Fixed,
    String,
    Object,
    NewId,
    Array,
    Fd,
}

#[derive(Debug)]
pub struct Enum {
    pub name: String,
    pub bitfield: bool,
    pub entries: Vec<Entry>,
}

#[derive(Debug)]
pub struct Entry {
    pub name: String,
    pub value: u32,
    pub summary: Option<String>,
}
