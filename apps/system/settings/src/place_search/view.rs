use rikka_app::prelude::*;
use rikka_weather::{Found, Place};
use rikka_widgets::{column, row};

use crate::place_search::{Finding, PlacePicking, Wording};

const RESULTS: &str = "settings-place-search-results";
const RESULT: &str = "settings-place-search-result";
const COUNTRY: f32 = 220.0;
const SPINNER: f32 = 16.0;

pub(crate) fn view<P: PlacePicking>(page: &P) -> impl View {
    let search = page.place_search();
    let searching = matches!(search.finding, Finding::Searching);
    column! {
        field(tr!("settings.place-search.country"), country_picker(page));
        row! {
            search_field(&search.query)
                .placeholder(tr!("settings.place-search.placeholder"))
                .on_change(|| {})
                .on_submit(|page: &mut P| page.place_search_mut().search::<P>())
                .grow(1.0);
            button(text(tr!("settings.place-search.search")))
                .secondary()
                .enabled(!searching)
                .on_press(|page: &mut P| page.place_search_mut().search::<P>());
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        if !matches!(search.finding, Finding::Idle) {
            motion::unfold(
                RESULTS,
                motion::swap((RESULTS, search.finding.stage()), results(page)),
            );
        }
    }
    .gap(Space::SNUG)
}

fn country_picker<P: PlacePicking>(page: &P) -> impl View {
    let search = page.place_search();
    let countries = &search.countries;
    let selected = search
        .country
        .as_deref()
        .and_then(|code| countries.position(code))
        .map_or(0, |at| at + 1);
    combo(selected)
        .options(
            std::iter::once(tr!("settings.place-search.any-country")).chain(
                countries
                    .listed()
                    .iter()
                    .map(|country| Label::from(country.name.as_str())),
            ),
        )
        .more(
            1 + countries.leading(),
            tr!("settings.place-search.more-countries"),
        )
        .on_select(|page: &mut P, at: usize| {
            page.place_search_mut().pick_country(at.checked_sub(1));
        })
        .width(COUNTRY)
}

fn results<P: PlacePicking>(page: &P) -> Element {
    match &page.place_search().finding {
        Finding::Idle => column! {}.build(),
        Finding::Searching => row! {
            spinner().extent(Length::px(SPINNER));
            text(tr!("settings.place-search.searching")).muted();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .build(),
        Finding::Failed(error) => {
            let reason = error.to_string();
            text(tr!(
                "settings.place-search.failed",
                reason = reason.as_str()
            ))
            .caption()
            .danger()
            .build()
        }
        Finding::Found(found) if found.places.is_empty() => {
            text(tr!("settings.place-search.nothing")).muted().build()
        }
        Finding::Found(found) => found_places(page, found).build(),
    }
}

fn found_places<P: PlacePicking>(page: &P, found: &Found) -> impl View {
    let wording = page.place_search().wording;
    column! {
        for place in &found.places {
            motion::unfold(
                (RESULT, spot_key(place)),
                found_row::<P>(place, page.holds(place), wording),
            );
        }
        text(found.attribution()).caption().faint();
    }
    .gap(Space::SNUG)
}

fn found_row<P: PlacePicking>(place: &Place, held: bool, wording: Wording) -> impl View {
    let picked = place.clone();
    let action = match held {
        true => wording.held,
        false => wording.pick,
    };
    row! {
        container(described(
            MaterialSymbol::LOCATION_ON,
            place.name.as_str(),
            place.area(),
        ))
        .grow(1.0)
        .shrink(1.0)
        .min_width(Length::px(0.0));
        button(text(Label::translated(action)))
            .secondary()
            .small()
            .enabled(!held)
            .on_press(move |page: &mut P| page.pick(picked.clone()));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}

pub(crate) fn described(
    symbol: MaterialSymbol,
    name: impl Into<Label>,
    area: Option<String>,
) -> impl View {
    row! {
        icon(symbol).color(palette().text_muted);
        column! {
            text(name).label().no_wrap();
            area.map(|area| text(area).caption().muted().no_wrap());
        }
        .gap(Space::HAIR)
        .shrink(1.0)
        .min_width(Length::px(0.0));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
}

pub(crate) fn spot_key(place: &Place) -> String {
    format!("{:.2},{:.2}", place.latitude, place.longitude)
}
