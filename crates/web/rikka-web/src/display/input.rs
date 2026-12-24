use rikka_engine_protocol::messages::{
    Compose, DragActions as WireActions, Modifiers as WireModifiers, Point as WirePoint, compose,
    pointer_event,
};
use rikka_types::{Key, Modifiers, Point, PointerButton};
use rikka_ui::{DragAction, DragActions};

pub(crate) const NOTCH: f32 = 120.0;

pub(crate) fn button(button: PointerButton) -> Option<pointer_event::Button> {
    match button {
        PointerButton::Primary => Some(pointer_event::Button::Primary),
        PointerButton::Middle => Some(pointer_event::Button::Middle),
        PointerButton::Secondary => Some(pointer_event::Button::Secondary),
        PointerButton::Back | PointerButton::Forward | PointerButton::Other(_) => None,
    }
}

pub(crate) fn modifiers(modifiers: Modifiers) -> WireModifiers {
    WireModifiers {
        shift: modifiers.shift,
        control: modifiers.control,
        alt: modifiers.alt,
        logo: modifiers.logo,
    }
}

pub(crate) fn device_point(at: Point, scale: f32) -> WirePoint {
    WirePoint {
        x: at.x * scale,
        y: at.y * scale,
    }
}

pub(crate) fn compose(view: u32, text: String, cursor: Option<std::ops::Range<usize>>) -> Compose {
    let units = |end: usize| {
        let end = text.floor_char_boundary(end);
        u32::try_from(text[..end].encode_utf16().count()).unwrap_or(u32::MAX)
    };
    let length = units(text.len());
    let (start, end) = cursor.map_or((length, length), |range| {
        (units(range.start), units(range.end))
    });
    let mut spans = Vec::new();
    if !text.is_empty() {
        spans.push(compose::Span {
            start: 0,
            end: length,
            style: compose::span::Style::Underline.into(),
        });
        if start < end {
            spans.push(compose::Span {
                start,
                end,
                style: compose::span::Style::Highlight.into(),
            });
        }
    }
    Compose {
        view,
        text,
        spans,
        selection_start: end,
        selection_end: end,
    }
}

pub(crate) fn wire_actions(actions: DragActions) -> WireActions {
    WireActions {
        copy: actions.contains(DragAction::Copy),
        r#move: actions.contains(DragAction::Move),
        link: actions.contains(DragAction::Copy),
    }
}

pub(crate) fn drag_actions(actions: WireActions) -> DragActions {
    match (actions.copy || actions.link, actions.r#move) {
        (true, true) => DragActions::COPY_OR_MOVE,
        (false, true) => DragActions::MOVE,
        _ => DragActions::COPY,
    }
}

pub(crate) fn beyond_dom_keys(key: Key) -> Option<char> {
    match key {
        Key::Char(character) if character.len_utf16() > 1 => Some(character),
        _ => None,
    }
}

pub(crate) fn dom_key(key: Key) -> String {
    let named = match key {
        Key::Char(character) => return character.to_string(),
        Key::Space => return " ".to_owned(),
        Key::F(number) => return format!("F{number}"),
        Key::Enter => "Enter",
        Key::Escape => "Escape",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Delete => "Delete",
        Key::Insert => "Insert",
        Key::ArrowUp => "ArrowUp",
        Key::ArrowDown => "ArrowDown",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::PrintScreen => "PrintScreen",
        Key::Menu => "ContextMenu",
        Key::BrowserBack => "BrowserBack",
        Key::BrowserForward => "BrowserForward",
        Key::BrowserRefresh => "BrowserRefresh",
        Key::BrowserHome => "BrowserHome",
        Key::Copy => "Copy",
        Key::Cut => "Cut",
        Key::Paste => "Paste",
        Key::Undo => "Undo",
        Key::Redo => "Redo",
        Key::Find => "Find",
        Key::AudioVolumeUp => "AudioVolumeUp",
        Key::AudioVolumeDown => "AudioVolumeDown",
        Key::AudioVolumeMute => "AudioVolumeMute",
        Key::MicrophoneVolumeMute => "MicrophoneVolumeMute",
        Key::MediaPlayPause => "MediaPlayPause",
        Key::MediaPause => "MediaPause",
        Key::MediaStop => "MediaStop",
        Key::MediaTrackNext => "MediaTrackNext",
        Key::MediaTrackPrevious => "MediaTrackPrevious",
        Key::MediaFastForward => "MediaFastForward",
        Key::MediaRewind => "MediaRewind",
        Key::BrightnessUp => "BrightnessUp",
        Key::BrightnessDown => "BrightnessDown",
        Key::KeyboardBrightnessUp | Key::KeyboardBrightnessDown | Key::KeyboardBrightnessToggle => {
            "Unidentified"
        }
        Key::Convert => "Convert",
        Key::NonConvert => "NonConvert",
        Key::ZenkakuHankaku => "ZenkakuHankaku",
        Key::KanaMode => "KanaMode",
        Key::Eisu => "Eisu",
        Key::HangulMode => "HangulMode",
        Key::HanjaMode => "HanjaMode",
        Key::ShiftLeft | Key::ShiftRight => "Shift",
        Key::ControlLeft | Key::ControlRight => "Control",
        Key::AltLeft | Key::AltRight => "Alt",
        Key::MetaLeft | Key::MetaRight => "Meta",
        Key::Unidentified => "Unidentified",
    };
    named.to_owned()
}
