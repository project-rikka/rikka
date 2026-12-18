use discord_core::{ChannelId, MIN_DEFAULT_CHANNELS, OnboardingMode, Prompt, RoleId, SpaceId};
use discord_hub::account::LinkedAccount;
use discord_hub::space_admin::SpaceAdmin;
use discord_hub::space_admin::overview::channels;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::space_admin::{hint, loading, picks, toggle};

const LONGEST_TITLE: usize = 100;
const LONGEST_OPTION: usize = 50;
const LONGEST_DESCRIPTION: usize = 100;

pub(super) fn view(admin: &SpaceAdmin, linked: &LinkedAccount, space: &SpaceId) -> Element {
    let text_channels = channels(linked, space, false);
    let mut roles: Vec<&discord_core::Role> = linked
        .roles(space)
        .iter()
        .filter(|role| !role.is_everyone(space) && !role.managed)
        .collect();
    roles.sort_by_key(|role| std::cmp::Reverse(role.position));
    let roles: Vec<(RoleId, String)> = roles
        .into_iter()
        .map(|role| (role.id, role.name.clone()))
        .collect();
    loading(&admin.onboarding, |edited| {
        let onboarding = &edited.draft;
        if let Some(at) = *admin.prompt_at
            && let Some(prompt) = onboarding.prompts.get(at)
        {
            return prompt_editor(admin, at, prompt, &text_channels, &roles);
        }
        let mode_at = usize::from(onboarding.mode == OnboardingMode::Advanced);
        column! {
            hint(tr!("discord.onboarding.hint"));
            field(
                tr!("discord.onboarding.enable"),
                switch(onboarding.enabled).on_toggle(|admin: &mut SpaceAdmin, on: bool| {
                    admin.edit_onboarding(|onboarding| onboarding.enabled = on);
                }),
            );
            field(
                tr!("discord.onboarding.mode"),
                segmented(mode_at)
                    .segment(tr!("discord.onboarding.mode-default"))
                    .segment(tr!("discord.onboarding.mode-advanced"))
                    .on_select(|admin: &mut SpaceAdmin, at: usize| {
                        let mode = match at {
                            0 => OnboardingMode::Default,
                            _ => OnboardingMode::Advanced,
                        };
                        admin.edit_onboarding(|onboarding| onboarding.mode = mode);
                    }),
            );
            section(
                tr!("discord.onboarding.default-channels", count = onboarding.default_channels.len() as i64, least = MIN_DEFAULT_CHANNELS as i64),
                picks(text_channels.clone(), &onboarding.default_channels, |admin, channel, on| {
                    admin.edit_onboarding(|onboarding| toggle(&mut onboarding.default_channels, channel, on));
                }),
            );
            section(
                tr!("discord.onboarding.questions"),
                column! {
                    column_of(onboarding.prompts.iter().enumerate().map(|(at, prompt)| prompt_card(at, prompt)))
                        .gap(Space::SNUG)
                        .fill_width();
                    button(text(tr!("discord.onboarding.add-question")))
                        .secondary()
                        .small()
                        .on_press(|admin: &mut SpaceAdmin| admin.add_prompt());
                }
                .gap(Space::SNUG)
                .fill_width(),
            );
        }
        .gap(Space::NORMAL)
        .fill_width()
        .any()
    })
}

fn prompt_card(at: usize, prompt: &Prompt) -> Element {
    card(
        row! {
            column! {
                text(match prompt.title.is_empty() {
                    true => tr!("discord.onboarding.untitled"),
                    false => Label::from(prompt.title.clone()),
                })
                .label()
                .semibold();
                text(tr!("discord.onboarding.option-count", count = prompt.options.len() as i64)).caption().muted();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            button(text(tr!("discord.admin.edit")))
                .ghost()
                .small()
                .on_press(move |admin: &mut SpaceAdmin| admin.open_prompt(at));
            button(icon(MaterialSymbol::DELETE).extent(Length::px(16.0)))
                .ghost()
                .small()
                .on_press(move |admin: &mut SpaceAdmin| {
                    admin.edit_onboarding(|onboarding| {
                        if at < onboarding.prompts.len() {
                            onboarding.prompts.remove(at);
                        }
                    });
                });
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .any()
}

fn prompt_editor(
    admin: &SpaceAdmin,
    at: usize,
    prompt: &Prompt,
    text_channels: &[(ChannelId, String)],
    roles: &[(RoleId, String)],
) -> Element {
    let options = prompt.options.iter().enumerate().map(|(index, option)| {
        let (Some(title), Some(description)) = (
            admin.docs.option_titles.get(index),
            admin.docs.option_descriptions.get(index),
        ) else {
            return spacer().any();
        };
        card(
            column! {
                row! {
                    text_field(title)
                        .placeholder(tr!("discord.onboarding.option-title"))
                        .max_len(LONGEST_OPTION)
                        .on_change(move |admin: &mut SpaceAdmin| {
                            let text = admin.docs.option_titles[index].text();
                            admin.edit_prompt(at, |prompt| prompt.options[index].title = text);
                        })
                        .grow(1.0);
                    button(icon(MaterialSymbol::CLOSE).extent(Length::px(14.0)))
                        .ghost()
                        .small()
                        .on_press(move |admin: &mut SpaceAdmin| admin.remove_option(at, index));
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width();
                text_field(description)
                    .placeholder(tr!("discord.onboarding.option-description"))
                    .max_len(LONGEST_DESCRIPTION)
                    .on_change(move |admin: &mut SpaceAdmin| {
                        let text = admin.docs.option_descriptions[index].text();
                        admin.edit_prompt(at, |prompt| prompt.options[index].description = text);
                    })
                    .fill_width();
                text(tr!("discord.onboarding.option-channels")).caption().semibold().muted();
                picks(text_channels.to_vec(), &option.channels, move |admin, channel, on| {
                    admin.edit_prompt(at, |prompt| toggle(&mut prompt.options[index].channels, channel, on));
                });
                text(tr!("discord.onboarding.option-roles")).caption().semibold().muted();
                picks(roles.to_vec(), &option.roles, move |admin, role, on| {
                    admin.edit_prompt(at, |prompt| toggle(&mut prompt.options[index].roles, role, on));
                });
            }
            .gap(Space::SNUG)
            .fill_width(),
        )
        .any()
    });
    column! {
        row! {
            button(text(tr!("discord.onboarding.back")))
                .ghost()
                .small()
                .on_press(|admin: &mut SpaceAdmin| admin.prompt_at.set(None));
        };
        text(tr!("discord.onboarding.question")).caption().semibold().muted();
        text_field(&admin.docs.prompt_title)
            .max_len(LONGEST_TITLE)
            .on_change(move |admin: &mut SpaceAdmin| {
                let title = admin.docs.prompt_title.text();
                admin.edit_prompt(at, |prompt| prompt.title = title);
            })
            .fill_width();
        field(
            tr!("discord.onboarding.single-select"),
            switch(prompt.single_select).on_toggle(move |admin: &mut SpaceAdmin, on: bool| {
                admin.edit_prompt(at, |prompt| prompt.single_select = on);
            }),
        );
        field(
            tr!("discord.onboarding.required"),
            switch(prompt.required).on_toggle(move |admin: &mut SpaceAdmin, on: bool| {
                admin.edit_prompt(at, |prompt| prompt.required = on);
            }),
        );
        field(
            tr!("discord.onboarding.in-onboarding"),
            switch(prompt.in_onboarding).on_toggle(move |admin: &mut SpaceAdmin, on: bool| {
                admin.edit_prompt(at, |prompt| prompt.in_onboarding = on);
            }),
        );
        field(
            tr!("discord.onboarding.dropdown"),
            switch(prompt.dropdown).on_toggle(move |admin: &mut SpaceAdmin, on: bool| {
                admin.edit_prompt(at, |prompt| prompt.dropdown = on);
            }),
        );
        column_of(options).gap(Space::SNUG).fill_width();
        button(text(tr!("discord.onboarding.add-option")))
            .secondary()
            .small()
            .on_press(move |admin: &mut SpaceAdmin| admin.add_option(at));
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}
