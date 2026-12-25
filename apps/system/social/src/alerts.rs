use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_kit::{Alert, AlertKind};
use social_workspace::PaneId;

use crate::social::Social;

const ROW: f32 = 72.0;
const FACE: f32 = 40.0;
const WIDTH: f32 = 680.0;

fn kind_symbol(kind: AlertKind) -> MaterialSymbol {
    match kind {
        AlertKind::Mention => MaterialSymbol::ALTERNATE_EMAIL,
        AlertKind::Reply => MaterialSymbol::REPLY,
        AlertKind::Message => MaterialSymbol::CHAT,
        AlertKind::Reaction => MaterialSymbol::FAVORITE,
        AlertKind::Follow => MaterialSymbol::PERSON_ADD,
        AlertKind::Repost => MaterialSymbol::REPEAT,
        AlertKind::Upload => MaterialSymbol::UPLOAD,
        AlertKind::Call => MaterialSymbol::CALL,
        AlertKind::Notice => MaterialSymbol::INFO,
    }
}

struct Line {
    alert: Alert,
    accent: Color,
    fresh: bool,
}

pub(crate) fn view(social: &Social, pane: PaneId, place: &Place) -> Element {
    let lines: Rc<Vec<Line>> = Rc::new(
        social
            .alerts()
            .into_iter()
            .filter_map(|alert| {
                let accent = social_surface::accent(social.surface(alert.service)?.service());
                Some(Line {
                    fresh: social.is_fresh(&alert),
                    alert,
                    accent,
                })
            })
            .collect(),
    );
    if lines.is_empty() {
        return status_page(MaterialSymbol::NOTIFICATIONS, tr!("social.alerts.empty"))
            .fill()
            .any();
    }
    let shown = Rc::clone(&lines);
    let named = Rc::clone(&lines);
    let opened = Rc::clone(&lines);
    container(
        lazy_column(lines.len(), move |slot| line(&shown[slot.index]))
            .uniform(Length::px(ROW))
            .place(place)
            .named(move |index| {
                named.get(index).map_or(0, |line| {
                    rikka_ui::hash_of((line.alert.service, &line.alert.account, &line.alert.id))
                })
            })
            .on_select(move |social: &mut Social, index: usize| {
                if let Some(line) = opened.get(index) {
                    social.open_alert(pane, &line.alert);
                }
            })
            .max_width(Length::px(WIDTH))
            .fill(),
    )
    .align_x(Align::Center)
    .fill()
    .any()
}

pub(crate) fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}

fn line(line: &Line) -> Element {
    let alert = &line.alert;
    let face = social_surface::pictures::face(alert.picture.as_deref(), &alert.title, FACE);
    row! {
        container(spacer())
            .size(Length::px(6.0), Length::px(6.0))
            .radius(3.0)
            .background(if line.fresh { line.accent } else { Color::TRANSPARENT });
        face;
        column! {
            row! {
                icon(kind_symbol(alert.kind)).extent(Length::px(16.0)).color(line.accent);
                text(alert.title.clone())
                    .label()
                    .weight(if line.fresh { font::BOLD } else { font::MEDIUM })
                    .no_wrap()
                    .grow(1.0)
                    .min_width(0.0);
                if let Some(when) = social_surface::time::since_millis(alert.at) {
                    text(when).caption().muted().no_wrap();
                }
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width();
            text(first_line(&alert.body)).caption().muted().no_wrap().fill_width();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::NONE))
    .height(ROW)
    .fill_width()
    .any()
}
