mod alerts;
mod desk;
mod finder;
mod finder_view;
mod header;
mod inbox;
mod places;
mod rail;
mod satellite;
mod saved;
mod services;
mod settings;
mod sharing;
mod sharing_view;
mod social;
mod start;
mod strip;
mod wording;

use rikka_app::WindowShape;
use rikka_app::prelude::*;
use rikka_dirs::Paths;
use rikka_ui_video::VideoStore;
use social_kit::Saves;
use social_surface::{Context, Opener, Translations};
use social_workspace::{Direction, Layouts};

use crate::social::Social;

pub(crate) const WIDTH: f32 = 1440.0;
pub(crate) const HEIGHT: f32 = 900.0;
const LEAST_WIDTH: f32 = 720.0;
const LEAST_HEIGHT: f32 = 520.0;

fn focus_chord(
    window: Window<Shared<Social>>,
    key: Key,
    direction: Direction,
) -> Window<Shared<Social>> {
    window.on_chord(
        key,
        Modifiers::CONTROL | Modifiers::ALT,
        move |social: &mut Social| {
            social.move_focus(direction);
        },
    )
}

fn window(social: Social) -> Window<Shared<Social>> {
    let shared = Shared::new(social);
    let window = Window::new(
        move |_| shared,
        |shared: &Shared<Social>| desk::view(shared.get()),
    )
    .title(tr!("social.title"))
    .size(WIDTH, HEIGHT)
    .min_size(LEAST_WIDTH, LEAST_HEIGHT)
    .on_start(Social::start)
    .on_open(|social: &mut Social, request: LaunchRequest| {
        for uri in request.uris() {
            social.follow(&uri.to_string(), false);
        }
    })
    .on_shape(|social: &mut Social, shape: WindowShape| social.shaped(shape))
    .on_focus(|social: &mut Social| social.focused(true))
    .on_blur(|social: &mut Social| social.focused(false))
    .on_close_request(Social::closing)
    .title_bar(|shared: &Shared<Social>| shared.get().takes_over().is_none())
    .caption(|shared: &Shared<Social>| desk::caption_bar(shared.get()))
    .on_chord(Key::Char('k'), Modifiers::CONTROL, Social::toggle_finder)
    .on_command(Command::Back, |social: &mut Social| {
        let pane = social.focus();
        social.back(pane);
    });
    [
        (Key::ArrowLeft, Direction::Left),
        (Key::ArrowRight, Direction::Right),
        (Key::ArrowUp, Direction::Up),
        (Key::ArrowDown, Direction::Down),
    ]
    .into_iter()
    .fold(window, |window, (key, direction)| {
        focus_chord(window, key, direction)
    })
}

rikka_app::global_allocator!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Paths::resolve()?;
    let folder = paths.state_dir().join("social");
    std::fs::create_dir_all(&folder)?;
    let (opener, requests) = Opener::new();
    let translations = Translations::open();
    let services = services::open(&Context::new(&paths, &opener, &translations))?;
    let social = Social::new(
        services,
        opener,
        requests,
        Layouts::open(&folder),
        Saves::open(&folder),
        translations,
    );
    App::new("rikka-social")
        .instance(Instance::single())
        .plays_video(VideoStore::default())
        .i18n(services::catalogs(rikka_i18n::embedded!()))
        .window(window(social))
        .run()?;
    rikka_web::wait_for_closed_runtimes();
    rikka_video::wait_for_closed_players();
    Ok(())
}
