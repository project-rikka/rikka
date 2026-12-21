use rikka_app::prelude::*;
use rikka_ui::Element;
use rikka_widgets::{column, row};
use wine_bottles::{Bottle, Category, DEPENDENCIES};
use wine_launch::Purpose;

use crate::run::Invocation;
use crate::wine::Wine;

const CATEGORIES: [Category; 4] = [
    Category::Runtimes,
    Category::DotNet,
    Category::Media,
    Category::Fonts,
];

impl Wine {
    fn install_dependency(&mut self, verb: &'static str) {
        if let Some(id) = self.selected.clone()
            && self.launch(&id, Invocation::Winetricks(vec![verb.to_owned()]))
        {
            self.tell(tr!("wine.dependencies.started", verb = verb));
        }
    }
}

fn category_label(category: Category) -> Label {
    match category {
        Category::Runtimes => tr!("wine.dependencies.runtimes"),
        Category::DotNet => tr!("wine.dependencies.dotnet"),
        Category::Media => tr!("wine.dependencies.media"),
        Category::Fonts => tr!("wine.dependencies.fonts"),
    }
}

pub(super) fn view(wine: &Wine, bottle: &Bottle) -> Element {
    let capable = wine
        .runner(&bottle.config.runner)
        .is_some_and(|runner| runner.capabilities.winetricks);
    if !capable {
        return status_page(
            MaterialSymbol::EXTENSION_OFF,
            tr!("wine.dependencies.unavailable"),
        )
        .fill()
        .any();
    }
    let installed = &wine.bottle.files.verbs;
    let installing: Vec<&String> = wine
        .runs_of(&bottle.id)
        .into_iter()
        .filter_map(|run| match &run.purpose {
            Purpose::Winetricks(verbs) => Some(verbs),
            _ => None,
        })
        .flatten()
        .collect();
    let busy = !installing.is_empty();
    let sections = CATEGORIES.map(|category| {
        let rows = DEPENDENCIES
            .iter()
            .filter(|dependency| dependency.category == category)
            .map(|dependency| {
                let verb = dependency.verb;
                let done = installed.iter().any(|known| known == verb);
                let installing = installing.iter().any(|running| *running == verb);
                row! {
                    column! {
                        text(dependency.title).label();
                        text(verb).caption().muted();
                    }
                    .gap(Space::HAIR)
                    .grow(1.0)
                    .min_width(0.0);
                    motion::swap(
                        (done, installing),
                        match (done, installing) {
                            (_, true) => spinner().extent(Length::px(20.0)).any(),
                            (true, false) => badge(tr!("wine.dependencies.installed"))
                                .symbol(MaterialSymbol::CHECK)
                                .tint(palette().success)
                                .any(),
                            (false, false) => button(labelled(MaterialSymbol::DOWNLOAD, tr!("wine.action.install")))
                                .secondary()
                                .enabled(!busy)
                                .on_press(move |wine: &mut Wine| wine.install_dependency(verb))
                                .any(),
                        },
                    );
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center)
                .fill_width()
                .any()
            })
            .collect::<Vec<_>>();
        column! {
            heading(category_label(category));
            card(column_of(rows).gap(Space::NORMAL).fill_width());
        }
        .gap(Space::SNUG)
        .fill_width()
        .any()
    });
    let body = column_of(sections)
        .gap(Space::ROOMY)
        .padding(Inset::edges(
            Space::NONE,
            Space::WIDE,
            Space::WIDE,
            Space::WIDE,
        ))
        .max_width(860.0)
        .fill_width();
    scrollable(body).fill().any()
}
