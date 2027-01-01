use rikka_compositor_desktop::{Drawn, Placement, SceneLayers, WindowId};
use rikka_compositor_geometry::{Logical, Rect};
use rikka_compositor_surface::{SurfaceId, Surfaces};
use rikka_compositor_types::OutputId;

use super::Windows;
use crate::animation::{Animations, Bars};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Around {
    pub(crate) layers: SceneLayers,
    pub(crate) bars: Bars,
}

#[derive(Clone, Copy, Debug)]
enum Owner {
    Overview,
    Fullscreen(WindowId),
    Desktop,
}

fn owner(windows: &Windows, output: OutputId) -> Owner {
    if overviewed(windows, output) {
        return Owner::Overview;
    }
    windows
        .desktop
        .fullscreen_on(output)
        .map_or(Owner::Desktop, Owner::Fullscreen)
}

pub(crate) fn drawn_on(
    windows: &Windows,
    surfaces: &Surfaces,
    output: OutputId,
    drawn: &mut Vec<Drawn>,
) {
    windows
        .desktop
        .drawn_into(surfaces, output, around(windows, surfaces, output), drawn);
}

pub(crate) fn around_shown(
    windows: &Windows,
    surfaces: &Surfaces,
    animations: &mut Animations,
    output: OutputId,
) -> Around {
    let owner = owner(windows, output);
    let rest = layers_around(windows, surfaces, output, owner);
    let fullscreen = match owner {
        Owner::Overview => {
            return Around {
                layers: rest,
                bars: Bars::Still,
            };
        }
        Owner::Fullscreen(window) => Some(window),
        Owner::Desktop => None,
    };
    let bars = animations.bars(output, fullscreen);
    let moving = fullscreen.is_some_and(|window| animations.moves(window));
    Around {
        layers: SceneLayers {
            top: bars.drawn(),
            backdrop: rest.backdrop || moving,
            ..rest
        },
        bars,
    }
}

pub(crate) fn around(windows: &Windows, surfaces: &Surfaces, output: OutputId) -> SceneLayers {
    layers_around(windows, surfaces, output, owner(windows, output))
}

fn layers_around(
    windows: &Windows,
    surfaces: &Surfaces,
    output: OutputId,
    owner: Owner,
) -> SceneLayers {
    let window = match owner {
        Owner::Overview => return SceneLayers::WITHOUT_WINDOWS,
        Owner::Desktop => return SceneLayers::ALL,
        Owner::Fullscreen(window) => window,
    };
    let desktop = &windows.desktop;
    let (Some(display), Some(window)) = (desktop.output(output), desktop.window(window)) else {
        return SceneLayers::ALL;
    };
    let Some(shown) = window.geometry().intersection(display.geometry()) else {
        return SceneLayers::ALL;
    };
    let hides = window.surface().is_some_and(|surface| {
        surfaces.get(surface).is_some_and(|state| {
            let corner = window.surface_location();
            state.opaque().iter().any(|region| {
                Rect::<i32, Logical>::new(region.loc + corner, region.size).contains_rect(shown)
            })
        })
    });
    let leaves_bars = window.placement() == Placement::Fullscreen
        && !window.geometry().contains_rect(display.geometry());
    SceneLayers {
        top: false,
        windows: true,
        backdrop: !hides && !leaves_bars,
    }
}

pub(crate) fn fullscreen_surface(windows: &Windows, output: OutputId) -> Option<SurfaceId> {
    match owner(windows, output) {
        Owner::Fullscreen(window) => windows.desktop.window(window)?.surface(),
        Owner::Overview | Owner::Desktop => None,
    }
}

pub(crate) fn overviewed(windows: &Windows, output: OutputId) -> bool {
    let desktop = &windows.desktop;
    let Some(area) = desktop.output(output).map(|output| output.geometry()) else {
        return false;
    };
    windows.overviews.iter().any(|layer| {
        desktop.layer(*layer).is_some_and(|layer| {
            layer.output() == output
                && layer.mapped()
                && layer.geometry().size.w >= area.size.w
                && layer.geometry().size.h >= area.size.h
        })
    })
}
