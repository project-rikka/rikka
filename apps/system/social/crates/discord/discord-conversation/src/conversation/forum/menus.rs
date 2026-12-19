use discord_core::{ForumSettings, PostLayout, PostSort};
use discord_hub::chat::Chat;
use discord_preferences::ForumView;
use rikka_app::prelude::*;
use rikka_widgets::row;

pub(super) fn sort_button(view: ForumView, settings: &ForumSettings) -> MenuButton {
    let (sort, layout) = (view.sort_in(settings), view.layout_in(settings));
    let resettable = view != ForumView::default();
    menu_button(
        row! {
            icon(MaterialSymbol::SWAP_VERT).extent(Length::px(18.0)).color(palette().text_muted);
            text(tr!("discord.forum.sort-view")).label().no_wrap();
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
        move || {
            vec![
                menu_header(tr!("discord.forum.sort-by")),
                menu_item(tr!("discord.forum.sort-activity"))
                    .selected(sort == PostSort::Activity)
                    .on_press(|chat: &mut Chat| chat.sort_posts(PostSort::Activity)),
                menu_item(tr!("discord.forum.sort-created"))
                    .selected(sort == PostSort::Created)
                    .on_press(|chat: &mut Chat| chat.sort_posts(PostSort::Created)),
                menu_separator(),
                menu_header(tr!("discord.forum.view-as")),
                menu_item(tr!("discord.forum.view-list"))
                    .icon(MaterialSymbol::VIEW_AGENDA)
                    .selected(layout == PostLayout::List)
                    .on_press(|chat: &mut Chat| chat.lay_out_posts(PostLayout::List)),
                menu_item(tr!("discord.forum.view-gallery"))
                    .icon(MaterialSymbol::GRID_VIEW)
                    .selected(layout == PostLayout::Gallery)
                    .on_press(|chat: &mut Chat| chat.lay_out_posts(PostLayout::Gallery)),
                menu_separator(),
                menu_item(tr!("discord.forum.reset"))
                    .icon(MaterialSymbol::RESTART_ALT)
                    .enabled(resettable)
                    .on_press(|chat: &mut Chat| chat.reset_forum_view()),
            ]
        },
    )
    .small()
}
