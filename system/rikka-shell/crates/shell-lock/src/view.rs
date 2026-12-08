use jiff::tz::TimeZone;
use rikka_dirs::passwd::Entry;
use rikka_power::Action;
use rikka_theme::Ground;
use rikka_types::{Color, CornerRadii, Rect, Size};
use rikka_ui::{
    Align, Counting, Element, Family, Inset, Justify, Label, Length, MaterialSymbol, Motion, Space,
    Spring, Styled, TextStyled, View, font, motion, text, theme, tr,
};
use rikka_widgets::{
    ControlSize, ImageFit, button, column, column_of, container, icon, image, row, spacer, spinner,
    text_field,
};
use shell_feeds::{dates, power_symbol};
use shell_kit::{Period, scrim};

use crate::backdrop::Backdrop;
use crate::gate::{Gate, Notice, PamQuestion};
use crate::guard::Guard;
use crate::inks::Inks;

const DAY: &str = "%A, %-d %B";

const CAPS: &str = "lock.caps";
const CHECKING: &str = "lock.checking";
const LAYOUT: &str = "lock.layout";
const SENDING: &str = "lock.sending";

const TOP: f32 = 0.11;
const CLOCK: f32 = 128.0;
const CLOCK_LINE: f32 = 136.0;
const DATE: f32 = 26.0;
const DATE_LINE: f32 = 1.5;
const CLOCK_SPAN: f32 = 560.0;
const BETWEEN: f32 = 0.16;

const FACE: f32 = 96.0;
const FACE_RING: f32 = 3.0;
const FIELD_WIDTH: f32 = 280.0;
const FIELD_HEIGHT: f32 = 46.0;
const FIELD_TEXT: f32 = 15.0;
const SUBMIT: f32 = 20.0;
const NOTE: f32 = 14.0;
const NOTES_SPAN: Size = Size::new(400.0, 72.0);

const POWER_ICON: f32 = 20.0;
const POWER_SPAN: Size = Size::new(88.0, 66.0);

const SHAKE: f32 = 18.0;
const SHAKING: Spring = Spring::new(0.16, 2600.0);

struct Zones {
    clock: Rect,
    sign_in: Rect,
    footer: Rect,
}

impl Zones {
    fn of(screen: Size, actions: usize) -> Zones {
        let edge = Space::LOOSE.px();
        let room = (screen.height - 2.0 * edge).max(0.0);
        let centred = |width: f32, top: f32, height: f32| {
            Rect::new((screen.width - width) / 2.0, top, width, height)
        };
        let clock = centred(CLOCK_SPAN, edge + room * TOP, CLOCK_LINE + DATE * DATE_LINE);
        let sign_in = centred(
            NOTES_SPAN.width,
            clock.max_y() + room * BETWEEN,
            FACE + 2.0 * FACE_RING + 2.0 * Space::LOOSE.px() + FIELD_HEIGHT + NOTES_SPAN.height,
        );
        let width = (0..actions)
            .map(|index| match index {
                0 => POWER_SPAN.width,
                _ => POWER_SPAN.width + Space::ROOMY.px(),
            })
            .sum::<f32>();
        let footer = Rect::new(
            screen.width - edge - width,
            screen.height - edge - POWER_SPAN.height,
            width,
            POWER_SPAN.height,
        );
        Zones {
            clock,
            sign_in,
            footer,
        }
    }
}

struct Looks {
    clock: Inks,
    sign_in: Inks,
    footer: Inks,
}

impl Looks {
    fn of(guard: &Guard) -> Looks {
        let theme = theme();
        let screen = guard.screen_size();
        let luminance = guard.media().and_then(|media| media.luminance(&theme));
        let unseen = Ground::of(theme.opaque_palette().background);
        let over = |zone: Rect| {
            let ground = luminance
                .as_ref()
                .map_or(unseen, |luminance| luminance.ground(zone, screen));
            Inks::over(&theme, ground)
        };
        let zones = Zones::of(screen, offered(guard).count());
        Looks {
            clock: over(zones.clock),
            sign_in: over(zones.sign_in),
            footer: over(zones.footer),
        }
    }
}

pub(crate) fn view(guard: &Guard) -> Element {
    let backdrop = Backdrop {
        picture: guard.media().map(|media| media.picture()),
    };
    let scene = column_of([backdrop.build(), content(guard, &Looks::of(guard))])
        .width(Length::FILL)
        .height(Length::FILL);
    scrim(scene, Guard::pressed).build()
}

fn content(guard: &Guard, looks: &Looks) -> Element {
    let gate = guard.gate();
    column! {
        spacer().height(Length::portion(TOP));
        clock(guard, looks.clock);
        spacer().height(Length::portion(BETWEEN));
        sign_in(guard, gate, looks.sign_in);
        spacer().grow(1.0);
        footer(guard, looks.footer);
    }
    .align_items(Align::Center)
    .padding(Space::LOOSE)
    .width(Length::FILL)
    .height(Length::FILL)
    .position(0.0, 0.0)
    .build()
}

fn clock(guard: &Guard, inks: Inks) -> Element {
    let now = guard
        .wall()
        .now(Period::Minute)
        .to_zoned(TimeZone::system());
    let day = now.strftime(DAY).to_string();
    let time = dates::time(now.hour(), now.minute());
    column! {
        text(time)
            .family(Family::parse(font::INTER_DISPLAY))
            .text_size(CLOCK)
            .line_height(CLOCK_LINE)
            .bold()
            .color(inks.display)
            .no_wrap()
            .odometer(Counting::Up);
        motion::roll(
            day.clone(),
            text(Label::from(day))
                .family(Family::parse(font::INTER_DISPLAY))
                .text_size(DATE)
                .semibold()
                .color(inks.display)
                .no_wrap(),
        );
    }
    .align_items(Align::Center)
    .build()
}

fn sign_in(guard: &Guard, gate: &Gate, inks: Inks) -> Element {
    column! {
        face(guard, gate, inks);
        field(guard, gate, inks);
        notes(guard, gate, inks);
    }
    .gap(Space::LOOSE)
    .align_items(Align::Center)
    .build()
}

fn face(guard: &Guard, gate: &Gate, inks: Inks) -> Element {
    let round = CornerRadii::uniform(FACE / 2.0);
    let shown = match guard.face() {
        Some(source) => image(source.clone())
            .fit(ImageFit::Cover)
            .radius(round)
            .width(Length::px(FACE))
            .height(Length::px(FACE))
            .build(),
        None => container(
            text(Label::from(
                gate.account().map(Entry::initial).unwrap_or_default(),
            ))
            .family(Family::parse(font::INTER_DISPLAY))
            .text_size(FACE * 0.42)
            .semibold()
            .color(inks.glyph),
        )
        .center()
        .background(inks.glass)
        .radius(round)
        .width(Length::px(FACE))
        .height(Length::px(FACE))
        .build(),
    };
    container(shown)
        .padding(Inset::all(FACE_RING))
        .background(inks.ring)
        .radius(CornerRadii::uniform(FACE / 2.0 + FACE_RING))
        .build()
}

fn field(guard: &Guard, gate: &Gate, inks: Inks) -> Element {
    let question = gate.question();
    let trailing = match gate.is_checking() {
        true => motion::mark(
            CHECKING,
            spinner().extent(Length::px(SUBMIT)).color(inks.glyph),
        ),
        false => motion::mark(
            SENDING,
            button(
                icon(MaterialSymbol::ARROW_FORWARD)
                    .extent(Length::px(SUBMIT))
                    .color(inks.glyph),
            )
            .icon_only()
            .ghost()
            .control_size(ControlSize::Small)
            .on_press(Guard::submit),
        ),
    };
    let typing = text_field(gate.typed())
        .plain(true)
        .secret(!question.as_ref().is_some_and(|question| question.echo))
        .font_size(FIELD_TEXT)
        .placeholder(placeholder(question.as_ref()))
        .placeholder_color(inks.hint)
        .caret_color(inks.typed)
        .autofocus(true)
        .claims_focus(true)
        .on_submit(Guard::submit)
        .on_key(Guard::key)
        .grow(1.0)
        .foreground(inks.typed)
        .keyed(("lock.field", guard.focus()));
    let shake = match guard.is_shaking() {
        true => SHAKE,
        false => 0.0,
    };
    container(
        row! {
            typing;
            trailing;
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill(),
    )
    .background(inks.glass)
    .border(1.0, inks.glass_edge)
    .radius(CornerRadii::uniform(FIELD_HEIGHT / 2.0))
    .padding(Inset::exact(0.0, Space::SNUG.px(), 0.0, Space::ROOMY.px()))
    .width(Length::px(FIELD_WIDTH))
    .height(Length::px(FIELD_HEIGHT))
    .offset(shake, 0.0)
    .animate(Motion::CustomSpring(SHAKING))
}

fn placeholder(question: Option<&PamQuestion>) -> Label {
    let label = question
        .map(|question| question.text.trim().trim_end_matches([':', '：']).trim())
        .filter(|label| !label.is_empty());
    match label {
        Some(label) => Label::from(label.to_owned()),
        None => tr!("shell.lock.password"),
    }
}

fn notes(guard: &Guard, gate: &Gate, inks: Inks) -> Element {
    let typing = guard.keyboard().typing();
    let layout = typing
        .has_multiple_layouts()
        .then(|| typing.layout.clone())
        .flatten();
    let notice = gate.notice().map(|notice| match notice {
        Notice::Refused => (tr!("shell.lock.refused"), inks.warning),
        Notice::Said { error, text } => (
            Label::from(text),
            match error {
                true => inks.warning,
                false => inks.soft,
            },
        ),
        Notice::Broken => (tr!("shell.lock.broken"), inks.warning),
    });
    column! {
        if let Some((label, ink)) = notice {
            motion::unfold(
                label.as_str().to_owned(),
                text(label).text_size(NOTE).medium().color(ink).no_wrap(),
            );
        }
        if typing.caps_lock {
            motion::unfold(
                CAPS,
                note(MaterialSymbol::KEYBOARD_CAPSLOCK, tr!("shell.lock.caps-lock"), inks.soft),
            );
        }
        if let Some(layout) = layout {
            motion::unfold(
                (LAYOUT, layout.clone()),
                note(MaterialSymbol::KEYBOARD, Label::from(layout), inks.soft),
            );
        }
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .build()
}

fn note(symbol: MaterialSymbol, label: Label, ink: Color) -> Element {
    row! {
        icon(symbol).extent(Length::px(NOTE + 2.0)).color(ink);
        text(label).text_size(NOTE).color(ink).no_wrap();
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .build()
}

fn offered(guard: &Guard) -> impl Iterator<Item = Action> + '_ {
    Action::ALL
        .into_iter()
        .filter(|action| guard.offers(*action))
}

fn footer(guard: &Guard, inks: Inks) -> Element {
    row! {
        for action in offered(guard) {
            power(action, inks);
        }
    }
    .gap(Space::ROOMY)
    .justify(Justify::End)
    .align_items(Align::End)
    .fill_width()
    .build()
}

fn power(action: Action, inks: Inks) -> Element {
    let label = match action {
        Action::PowerOff => tr!("shell.lock.power-off"),
        Action::Reboot => tr!("shell.lock.reboot"),
        Action::Suspend => tr!("shell.lock.suspend"),
    };
    column! {
        container(
            button(icon(power_symbol(action)).extent(Length::px(POWER_ICON)).color(inks.glyph))
                .icon_only()
                .ghost()
                .control_size(ControlSize::Large)
                .on_press(move |guard: &mut Guard| guard.ask(action)),
        )
        .background(inks.glass)
        .border(1.0, inks.glass_edge)
        .radius(CornerRadii::uniform(ControlSize::Large.height() / 2.0));
        text(label).caption().medium().color(inks.soft).no_wrap();
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .build()
}
