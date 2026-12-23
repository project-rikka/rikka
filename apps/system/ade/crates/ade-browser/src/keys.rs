use crate::Told;

const ALT: u8 = 1;
const CONTROL: u8 = 2;
const META: u8 = 4;
const SHIFT: u8 = 8;

const MODIFIERS: [(&str, u8); 8] = [
    ("alt", ALT),
    ("cmd", META),
    ("control", CONTROL),
    ("ctrl", CONTROL),
    ("meta", META),
    ("option", ALT),
    ("shift", SHIFT),
    ("super", META),
];

const NAMED: [(&str, &str, &str, u32); 19] = [
    ("alt", "Alt", "AltLeft", 18),
    ("arrowdown", "ArrowDown", "ArrowDown", 40),
    ("arrowleft", "ArrowLeft", "ArrowLeft", 37),
    ("arrowright", "ArrowRight", "ArrowRight", 39),
    ("arrowup", "ArrowUp", "ArrowUp", 38),
    ("backspace", "Backspace", "Backspace", 8),
    ("control", "Control", "ControlLeft", 17),
    ("delete", "Delete", "Delete", 46),
    ("end", "End", "End", 35),
    ("enter", "Enter", "Enter", 13),
    ("escape", "Escape", "Escape", 27),
    ("home", "Home", "Home", 36),
    ("insert", "Insert", "Insert", 45),
    ("meta", "Meta", "MetaLeft", 91),
    ("pagedown", "PageDown", "PageDown", 34),
    ("pageup", "PageUp", "PageUp", 33),
    ("shift", "Shift", "ShiftLeft", 16),
    ("space", " ", "Space", 32),
    ("tab", "Tab", "Tab", 9),
];

const ALIASES: [(&str, &str); 7] = [
    ("del", "delete"),
    ("down", "arrowdown"),
    ("esc", "escape"),
    ("left", "arrowleft"),
    ("return", "enter"),
    ("right", "arrowright"),
    ("up", "arrowup"),
];

const FIRST_FUNCTION_KEY: u32 = 112;
const FUNCTION_KEYS: u32 = 24;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Press {
    pub(crate) modifiers: u8,
    pub(crate) key: String,
    pub(crate) code: String,
    pub(crate) virtual_key: u32,
    pub(crate) text: Option<String>,
}

pub(crate) fn modifiers(names: &str) -> Told<u8> {
    names
        .split('+')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .try_fold(0, |held, name| Ok(held | modifier(name)?))
}

fn modifier(name: &str) -> Told<u8> {
    let lowered = name.to_lowercase();
    MODIFIERS
        .iter()
        .find(|(known, _)| *known == lowered)
        .map(|(_, bit)| *bit)
        .ok_or_else(|| format!("\"{name}\" is no modifier; use ctrl, shift, alt or meta"))
}

pub(crate) fn press(chord: &str) -> Told<Press> {
    let chord = chord.trim();
    let (held, key) = match chord.strip_suffix("++") {
        Some(held) => (held, "+"),
        None => match chord.rsplit_once('+') {
            Some((held, key)) if !key.is_empty() => (held, key),
            _ => ("", chord),
        },
    };
    let modifiers = modifiers(held)?;
    let lowered = key.to_lowercase();
    let lowered = ALIASES
        .iter()
        .find(|(alias, _)| *alias == lowered)
        .map_or(lowered.as_str(), |(_, name)| *name);
    let types = modifiers & !SHIFT == 0;
    if let Some((_, name, code, virtual_key)) = NAMED.iter().find(|(known, ..)| *known == lowered) {
        return Ok(Press {
            modifiers,
            key: (*name).to_owned(),
            code: (*code).to_owned(),
            virtual_key: *virtual_key,
            text: match *name {
                "Enter" => Some("\r".to_owned()),
                " " if types => Some(" ".to_owned()),
                _ => None,
            },
        });
    }
    let function = lowered
        .strip_prefix('f')
        .and_then(|number| number.parse::<u32>().ok())
        .filter(|number| (1..=FUNCTION_KEYS).contains(number));
    if let Some(number) = function {
        return Ok(Press {
            modifiers,
            key: format!("F{number}"),
            code: format!("F{number}"),
            virtual_key: FIRST_FUNCTION_KEY + number - 1,
            text: None,
        });
    }
    let mut characters = key.chars();
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return Err(format!(
            "\"{key}\" is no key; name one such as Enter, Tab, ArrowDown, F5 or a character"
        ));
    };
    let typed = match modifiers & SHIFT != 0 {
        true => character.to_uppercase().to_string(),
        false => character.to_string(),
    };
    let upper = character.to_ascii_uppercase();
    let code = match upper {
        'A'..='Z' => format!("Key{upper}"),
        '0'..='9' => format!("Digit{upper}"),
        _ => String::new(),
    };
    Ok(Press {
        modifiers,
        virtual_key: match upper {
            'A'..='Z' | '0'..='9' => u32::from(upper),
            _ => 0,
        },
        text: types.then(|| typed.clone()),
        key: typed,
        code,
    })
}
