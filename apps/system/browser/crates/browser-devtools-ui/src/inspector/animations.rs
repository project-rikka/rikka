use std::sync::Arc;

use browser_devtools::{ActorId, AnimationPlayer};
use rikka_app::prelude::*;

use crate::inspector::InspectorPanel;
use crate::live::Live;
use crate::toolbox::Toolbox;
use crate::widgets::{code, empty, glyph, toggle};

const TRACK: f32 = 14.0;

impl InspectorPanel {
    fn player_actors(&self) -> Vec<ActorId> {
        self.players
            .iter()
            .map(|player| player.actor.clone())
            .collect()
    }

    pub(crate) fn play_animations(&mut self, live: &Live, play: bool) {
        let Some(animations) = live.animations() else {
            return;
        };
        let players = self.player_actors();
        let request = match play {
            true => crate::live::boxed(animations.play(&players)),
            false => crate::live::boxed(animations.pause(&players)),
        };
        live.run(request, |toolbox: &mut Toolbox, ()| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.inspector.refresh_sidebar(&live);
            }
        });
    }

    pub(crate) fn seek_animations(&mut self, live: &Live, time: f64) {
        let Some(animations) = live.animations() else {
            return;
        };
        let players = self.player_actors();
        live.run(
            animations.set_current_time(&players, time, true),
            |toolbox: &mut Toolbox, ()| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.refresh_sidebar(&live);
                }
            },
        );
    }
}

fn span(players: &[AnimationPlayer]) -> f64 {
    players
        .iter()
        .filter_map(AnimationPlayer::total_duration)
        .filter(|duration| duration.is_finite())
        .fold(0.0_f64, f64::max)
        .max(1.0)
}

fn scrubbed(players: &[AnimationPlayer], total: f64) -> f32 {
    players
        .iter()
        .filter_map(|player| player.current_time)
        .fold(0.0_f64, f64::max)
        .div_euclid(1.0)
        .min(total)
        .max(0.0) as f32
        / total as f32
}

fn kind_color(player: &AnimationPlayer) -> Color {
    match player.kind.as_deref() {
        Some("cssanimation") => palette().accent,
        Some("csstransition") => palette().success,
        _ => palette().warning,
    }
}

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let players = Arc::clone(&toolbox.inspector.players);
    if players.is_empty() {
        return empty(MaterialSymbol::ANIMATION, tr!("devtools.animations.empty"));
    }
    let total = span(&players);
    let paused = players.iter().all(|player| player.play_state == "paused");
    let bar = crate::widgets::bar([
        toggle(
            match paused {
                true => MaterialSymbol::PLAY_ARROW,
                false => MaterialSymbol::PAUSE,
            },
            false,
        )
        .on_press(move |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.inspector.play_animations(&live, paused);
            }
        })
        .tooltip(match paused {
            true => tr!("devtools.animations.play"),
            false => tr!("devtools.animations.pause"),
        }),
        glyph(MaterialSymbol::REPLAY)
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.seek_animations(&live, 0.0);
                }
            })
            .tooltip(tr!("devtools.animations.rewind")),
        slider(scrubbed(&players, total))
            .range(0.0..=1.0)
            .on_commit(move |toolbox: &mut Toolbox, fraction: f32| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox
                        .inspector
                        .seek_animations(&live, f64::from(fraction) * total);
                }
            })
            .grow(1.0)
            .min_width(60.0)
            .any(),
        code(crate::widgets::duration(total)).muted().any(),
    ]);
    let rows = players.iter().map(|player| {
        let duration = player.duration.unwrap_or(0.0);
        let iterations = player.iteration_count.unwrap_or(1.0).min(1000.0);
        let start = (player.delay / total).clamp(0.0, 1.0) as f32;
        let width = ((duration * iterations) / total).clamp(0.0, 1.0 - f64::from(start)) as f32;
        let current = player
            .current_time
            .map(|time| (time / total).clamp(0.0, 1.0) as f32);
        let track = container(
            column_of(
                [
                    Some(
                        row_of([
                            spacer().width(Length::portion(start)).any(),
                            container(spacer())
                                .background(kind_color(player).with_alpha(0.6))
                                .radius(Corner::Item)
                                .width(Length::portion(width.max(0.01)))
                                .height(TRACK)
                                .any(),
                        ])
                        .fill_width()
                        .any(),
                    ),
                    current.map(|current| {
                        row_of([
                            spacer().width(Length::portion(current)).any(),
                            container(spacer())
                                .background(palette().danger)
                                .size(2.0, 6.0)
                                .any(),
                        ])
                        .fill_width()
                        .any()
                    }),
                ]
                .into_iter()
                .flatten(),
            )
            .fill_width(),
        )
        .grow(1.0);
        let name = match player.name.is_empty() {
            true => player.kind.clone().unwrap_or_default(),
            false => player.name.clone(),
        };
        let details = format!(
            "{} · {} · {}",
            crate::widgets::duration(duration),
            match player.iteration_count {
                Some(count) => format!("×{count}"),
                None => "∞".to_owned(),
            },
            player.easing
        );
        row_of([
            column_of([
                code(name).any(),
                text(details).caption().muted().no_wrap().any(),
            ])
            .width(Length::portion(0.35))
            .any(),
            track.any(),
        ])
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .fill_width()
        .any()
    });
    column_of([bar, scrollable(column_of(rows).fill_width()).fill().any()])
        .fill()
        .any()
}
