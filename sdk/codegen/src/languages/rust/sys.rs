use std::cmp::Ordering;

use askama::Template;

use crate::abi::{self, Abi, Return};
use crate::languages::c::{self, docs};
use crate::languages::projection::Linker;
use crate::languages::rust::layout::{self, INDENT, WIDTH, pad};
use crate::languages::rust::spelling::{DESTROY_FN, Path, Spelling};
use crate::languages::rust::types::derives;
use crate::languages::rust_names::{ident, primitive};
use crate::languages::rustdoc;
use crate::model::{ConstantValue, Id};

const OPAQUE: &str = "    _opaque: [u8; 0],\n    _marker: PhantomData<(*mut u8, PhantomPinned)>,\n";

#[derive(Template)]
#[template(path = "rust/sys/lib.rs.j2", escape = "none")]
pub(super) struct Bindings {
    library: String,
    doc: String,
    items: String,
    functions: String,
}

impl Bindings {
    pub(super) fn new(rust: &Spelling, abi: &Abi, sentence: &str, environment: &str) -> Self {
        let api = rust.api;
        let spelling = &rust.c;
        let mut paragraphs = vec![format!(
            "{sentence}; the `{}` crate wraps them safely.",
            api.name
        )];
        paragraphs.extend(spelling.body(&api.doc.body));
        paragraphs.push(format!(
            "The library is found through pkg-config, or in the folder `{environment}` names."
        ));
        let mut items = vec![versions(spelling)];
        items.push(constants(spelling));
        items.push(strings(spelling));
        items.extend(structs(spelling));
        items.extend(enums(spelling));
        items.extend(flags(spelling));
        items.extend(handles(spelling));
        items.push(callbacks(rust));
        let mut functions = vec![declaration(
            &rustdoc::outer(
                &pad(INDENT),
                &["Releases a string the SDK returned. A string whose data is NULL is ignored."],
            ),
            &spelling.type_name("string_free"),
            &[format!("string: {}", spelling.type_name("string"))],
            None,
        )];
        functions.extend(abi.functions.iter().map(|function| {
            let params: Vec<String> = function
                .slots(api)
                .iter()
                .map(|slot| {
                    format!(
                        "{}: {}",
                        ident(&slot.name),
                        rust.raw_slot(slot, Path::Local)
                    )
                })
                .collect();
            let returns = match function.returns() {
                Return::Void => None,
                Return::Value(value) => Some(rust.raw_value(value, Path::Local)),
                Return::Str => Some(spelling.type_name("str")),
                Return::String => Some(spelling.type_name("string")),
                Return::Object(class) => {
                    Some(format!("*mut {}", spelling.type_name(&api[class].name)))
                }
            };
            declaration(
                &rustdoc::outer(&pad(INDENT), &docs::function(spelling, function)),
                &spelling.abi_function(function),
                &params,
                returns,
            )
        }));
        Self {
            library: api.name.clone(),
            doc: rustdoc::inner(&paragraphs),
            items: items.join("\n"),
            functions: functions.join("\n"),
        }
    }
}

fn versions(spelling: &c::Spelling) -> String {
    let api = spelling.api;
    let version = api.version;
    let constant = |name: &str, doc: &str, value: u32| {
        format!(
            "{}pub const {}: u32 = {value};\n",
            rustdoc::outer("", &[doc]),
            spelling.macro_name(name)
        )
    };
    [
        constant(
            "version_major",
            "The major version these bindings declare.",
            version.major,
        ),
        constant(
            "version_minor",
            "The minor version these bindings declare.",
            version.minor,
        ),
        constant(
            "version_patch",
            "The patch version these bindings declare.",
            version.patch,
        ),
        constant(
            "header_version",
            "The version these bindings declare, packed as major << 22 | minor << 12 | patch.",
            version.packed(),
        ),
    ]
    .concat()
}

fn constants(spelling: &c::Spelling) -> String {
    let api = spelling.api;
    let mut out = format!(
        "{}pub const {}: usize = usize::MAX;\n",
        rustdoc::outer(
            "",
            &[format!(
                "As a {} length: the string is NUL-terminated.",
                spelling.type_name("str")
            )]
        ),
        spelling.macro_name("strlen")
    );
    for constant in &api.constants {
        let ty = primitive(constant.ty);
        let value = match constant.value {
            ConstantValue::Maximum => format!("{ty}::MAX"),
            ConstantValue::Integer(value) => value.to_string(),
            ConstantValue::Float(value) => format!("{value:?}"),
        };
        out.push_str(&format!(
            "{}pub const {}: {ty} = {value};\n",
            rustdoc::outer("", &spelling.body(&constant.doc.body)),
            spelling.macro_name(&constant.name)
        ));
    }
    out
}

fn strings(spelling: &c::Spelling) -> String {
    let borrowed = spelling.type_name("str");
    let string = spelling.type_name("string");
    let strlen = spelling.macro_name("strlen");
    let free = spelling.type_name("string_free");
    format!(
        "{}#[repr(C)]\n#[derive(Clone, Copy, Debug)]\npub struct {borrowed} {{\n    pub data: *const c_char,\n    pub length: usize,\n}}\n\n{}#[repr(C)]\n#[derive(Clone, Copy, Debug)]\npub struct {string} {{\n    pub data: *mut c_char,\n    pub length: usize,\n}}\n",
        rustdoc::outer(
            "",
            &[
                "A borrowed UTF-8 string: `length` bytes at `data`, not necessarily NUL-terminated.".to_owned(),
                format!(
                    "A `length` of {strlen} means `data` is NUL-terminated. `data` may be NULL only when `length` is 0."
                ),
            ]
        ),
        rustdoc::outer(
            "",
            &[format!(
                "A UTF-8 string the caller owns: `length` bytes at `data`, followed by a NUL. Release it with {free}()."
            )]
        ),
    )
}

fn structs(spelling: &c::Spelling) -> Vec<String> {
    spelling
        .api
        .structs
        .iter()
        .map(|item| {
            let mut out = rustdoc::outer("", &spelling.body(&item.doc.body));
            out.push_str(&format!(
                "#[repr(C)]\n#[derive({})]\npub struct {} {{\n",
                derives(item),
                spelling.type_name(&item.name)
            ));
            for field in &item.fields {
                out.push_str(&rustdoc::outer(
                    &pad(INDENT),
                    &spelling.body(&field.doc.body),
                ));
                out.push_str(&format!(
                    "    pub {}: {},\n",
                    ident(&field.name),
                    primitive(field.ty)
                ));
            }
            out.push_str("}\n");
            out
        })
        .collect()
}

fn enums(spelling: &c::Spelling) -> Vec<String> {
    let api = spelling.api;
    Id::all(&api.enums)
        .map(|id| {
            let item = &api[id];
            let name = spelling.type_name(&item.name);
            let mut out = format!(
                "{}pub type {name} = u32;\n",
                rustdoc::outer("", &spelling.body(&item.doc.body))
            );
            for (index, variant) in item.variants.iter().enumerate() {
                out.push_str(&format!(
                    "{}pub const {}: {name} = {};\n",
                    rustdoc::outer("", &spelling.body(&variant.doc.body)),
                    spelling.variant(id, index),
                    variant.value
                ));
            }
            out
        })
        .collect()
}

fn flags(spelling: &c::Spelling) -> Vec<String> {
    let api = spelling.api;
    Id::all(&api.flags)
        .map(|id| {
            let item = &api[id];
            let name = spelling.type_name(&item.name);
            let mut out = format!(
                "{}pub type {name} = u32;\npub const {}: {name} = 0;\n",
                rustdoc::outer("", &spelling.body(&item.doc.body)),
                spelling.macro_name(&format!("{}_none", item.value_prefix))
            );
            for (index, flag) in item.flags.iter().enumerate() {
                out.push_str(&format!(
                    "{}pub const {}: {name} = 0x{:x};\n",
                    rustdoc::outer("", &spelling.body(&flag.doc.body)),
                    spelling.flag(id, index),
                    flag.value
                ));
            }
            out
        })
        .collect()
}

fn handles(spelling: &c::Spelling) -> Vec<String> {
    let api = spelling.api;
    Id::all(&api.classes)
        .map(|id| {
            format!(
                "{}#[repr(C)]\n#[derive(Debug)]\npub struct {} {{\n{OPAQUE}}}\n",
                rustdoc::outer("", &docs::handle(spelling, id)),
                spelling.type_name(&api[id].name)
            )
        })
        .collect()
}

fn callbacks(rust: &Spelling) -> String {
    let api = rust.api;
    let spelling = &rust.c;
    let destroy = type_alias(
        &rustdoc::outer(
            "",
            &["Releases the userdata of a closure once the SDK no longer needs it."],
        ),
        &spelling.type_name(DESTROY_FN),
        &[format!("{}: *mut c_void", abi::USERDATA)],
    );
    let mut aliases = vec![destroy];
    aliases.extend(api.callbacks.iter().map(|callback| {
        let params: Vec<String> = abi::callback_slots(callback)
            .iter()
            .map(|slot| {
                format!(
                    "{}: {}",
                    ident(&slot.name),
                    rust.raw_slot(slot, Path::Local)
                )
            })
            .collect();
        type_alias(
            &rustdoc::outer("", &docs::callback(spelling, callback)),
            &spelling.type_name(&callback.name),
            &params,
        )
    }));
    aliases.join("\n")
}

fn type_alias(doc: &str, name: &str, params: &[String]) -> String {
    let function = format!("unsafe extern \"C\" fn({})", params.join(", "));
    let target = format!("Option<{function}>");
    let line = format!("pub type {name} = {target};");
    if line.len() <= WIDTH {
        return format!("{doc}{line}\n");
    }
    let next = format!("{}{target};", pad(INDENT));
    if next.len() <= WIDTH {
        return format!("{doc}pub type {name} =\n{next}\n");
    }
    let inner = format!("{}{function},", pad(INDENT));
    if inner.len() <= WIDTH {
        return format!("{doc}pub type {name} = Option<\n{inner}\n>;\n");
    }
    let mut out = format!(
        "{doc}pub type {name} = Option<\n{}unsafe extern \"C\" fn(\n",
        pad(INDENT)
    );
    for param in params {
        out.push_str(&format!("{}{param},\n", pad(2 * INDENT)));
    }
    out.push_str(&format!("{}),\n>;\n", pad(INDENT)));
    out
}

fn declaration(doc: &str, name: &str, params: &[String], returns: Option<String>) -> String {
    let head = format!("{}pub fn {name}({})", pad(INDENT), params.join(", "));
    let Some(returns) = returns else {
        let line = format!("{head};");
        return match line.len() <= WIDTH {
            true => format!("{doc}{line}\n"),
            false => vertical_declaration(doc, name, params, ""),
        };
    };
    let line = format!("{head} -> {returns};");
    match line.len().cmp(&WIDTH) {
        Ordering::Less => format!("{doc}{line}\n"),
        Ordering::Equal => format!("{doc}{head}\n{}-> {returns};\n", pad(INDENT)),
        Ordering::Greater => vertical_declaration(doc, name, params, &format!(" -> {returns}")),
    }
}

fn vertical_declaration(doc: &str, name: &str, params: &[String], returns: &str) -> String {
    let lines = layout::vertical(
        INDENT,
        &format!("pub fn {name}("),
        params,
        &format!("){returns};"),
    );
    format!("{doc}{}", layout::indented(0, &lines))
}
