use browser_pages::Cause;
use rikka_app::prelude::*;
use rikka_web::ExtensionCommand;
use rikka_widgets::{column, row};

use crate::extensions::service::Installed;
use crate::omnibox::Opening;
use crate::shell::Shell;
use crate::widgets::favicon;
use browser_model::ProfileId;
use browser_pages::Internal;

const GALLERY: &str = "https://chromewebstore.google.com/category/extensions";
const MANAGER: &str = "chrome://extensions/";
const WIDEST: f32 = 760.0;
const ICON: f32 = 32.0;

fn profile_here(shell: &Shell) -> ProfileId {
    let key = shell.model().profile_here(shell.id());
    shell.browser().settings_profile(key)
}

impl Shell {
    fn command_extension(&self, id: &str, command: ExtensionCommand) {
        let key = self.model().profile_here(self.id());
        if let Some(runtime) = self.browser().running_engine(key) {
            runtime.command_extension(id, command);
        }
    }

    fn open_page(&mut self, address: String) {
        self.open_address(address, Opening::NewTab);
    }
}

fn page_button(label: Label, address: String) -> Button {
    button(text(label))
        .small()
        .on_press(move |shell: &mut Shell| shell.open_page(address.clone()))
}

fn card(Installed { extension, icon }: &Installed) -> Element {
    let command = |command: fn(bool) -> ExtensionCommand| {
        let id = extension.id.clone();
        move |shell: &mut Shell, on: bool| shell.command_extension(&id, command(on))
    };
    let enable = command(|on| match on {
        true => ExtensionCommand::Enable,
        false => ExtensionCommand::Disable,
    });
    let allow = command(ExtensionCommand::AllowInPrivate);
    let removed = extension.id.clone();
    let description = extension.description.clone();
    let version = extension.version.clone();
    container(
        column! {
            row! {
                favicon(icon.as_ref(), MaterialSymbol::EXTENSION, ICON);
                column! {
                    text(extension.name.clone()).label().semibold().no_wrap();
                    (!version.is_empty()).then(|| text(version).caption().muted());
                }
                .gap(Space::HAIR)
                .grow(1.0)
                .min_width(0.0);
                switch(extension.enabled)
                    .enabled(!extension.required)
                    .on_toggle(enable);
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center)
            .fill_width();
            (!description.is_empty()).then(|| text(description).caption().muted().fill_width());
            checkbox(extension.allowed_in_private)
                .label(text(tr!("browser.extensions.private")).caption())
                .on_toggle(allow);
            row! {
                extension.options_uri.clone().map(|options| {
                    page_button(tr!("browser.extensions.options"), options).secondary()
                });
                page_button(
                    tr!("browser.extensions.details"),
                    format!("{MANAGER}?id={}", extension.id),
                )
                .secondary();
                spacer().grow(1.0);
                button(text(tr!("browser.extensions.remove")))
                    .danger()
                    .small()
                    .enabled(!extension.required)
                    .on_press(move |shell: &mut Shell| {
                        shell.command_extension(&removed, ExtensionCommand::Uninstall)
                    });
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::SNUG)
        .fill_width(),
    )
    .padding(Inset::all(Space::NORMAL))
    .background(palette().surface)
    .border(1.0, palette().outline.with_alpha(0.5))
    .radius(Corner::Panel)
    .fill_width()
    .any()
}

fn sources() -> [Button; 2] {
    [
        page_button(tr!("browser.extensions.advanced"), MANAGER.to_owned()).secondary(),
        page_button(tr!("browser.extensions.find"), GALLERY.to_owned()).primary(),
    ]
}

pub(crate) fn page(shell: &Shell) -> Element {
    let installed = shell.browser().extensions().installed(profile_here(shell));
    let listed = match installed.is_empty() {
        true => motion::swap("none", text(tr!("browser.extensions.none")).muted()),
        false => motion::swap(
            "cards",
            column_of(installed.iter().map(|installed| {
                motion::unfold(
                    installed.extension.id.clone(),
                    animated_position(card(installed)),
                )
            }))
            .gap(Space::NORMAL)
            .fill_width(),
        ),
    };
    scrollable(
        column! {
            row! {
                text(tr!("browser.extensions.title")).title().grow(1.0).min_width(0.0);
                row_of(sources()).gap(Space::SNUG);
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center)
            .fill_width();
            text(tr!("browser.extensions.explained")).caption().muted().fill_width();
            listed;
        }
        .gap(Space::WIDE)
        .padding(Inset::all(Space::WIDE))
        .max_width(WIDEST)
        .fill_width(),
    )
    .fill()
    .any()
}

pub(crate) fn section(shell: &Shell) -> Element {
    let count = shell
        .browser()
        .extensions()
        .installed(profile_here(shell))
        .len();
    rikka_widgets::page([rikka_widgets::section(
        tr!("browser.extensions.title"),
        column! {
            text(tr!("browser.extensions.installed", count = count as i64)).fill_width();
            row! {
                button(text(tr!("browser.extensions.manage")))
                    .secondary()
                    .small()
                    .on_press(|shell: &mut Shell| {
                        shell.go(Internal::Extensions.address(), Cause::Typed)
                    });
                row_of(sources()).gap(Space::SNUG);
            }
            .gap(Space::SNUG);
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )])
    .any()
}
