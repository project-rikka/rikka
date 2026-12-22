use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use animator_assistant::{ScreenChange, ScreenShown};
use animator_look::Name;
use animator_look::screen::{BRIGHTNESS, CAMERA, FIT, IMAGE, LOOP, SOURCE, SPEED, START, VIDEO};
use animator_screen::{Display, Source, SourceKind, SurfaceRole};
use rikka_assist_steps::unknown;
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_shader_graph::SocketValue;
use serde_json::{Value as Json, json};

use super::{Outcome, ServeError};
use crate::animator::Animator;
use crate::animator::screens::{ItemScreen, camera_display, mirror_display};
use crate::arrival::{Media, MediaKind};

fn number(value: f32) -> SocketValue {
    SocketValue::from(value)
}

fn asset(path: &Path) -> SocketValue {
    SocketValue::Asset(path.to_string_lossy().into_owned())
}

fn media_of<'a>(media: &'a BTreeMap<PathBuf, Media>, path: &Path) -> Result<&'a Media, ServeError> {
    media.get(path).ok_or_else(|| ServeError::Unread {
        file: path.display().to_string(),
    })
}

fn source_sockets(shown: &ScreenShown) -> Vec<(&'static str, SocketValue)> {
    let source = |kind: SourceKind| (SOURCE, number(kind.option() as f32));
    match shown {
        ScreenShown::Off => vec![source(SourceKind::Off)],
        ScreenShown::Mirror => vec![source(SourceKind::Mirror)],
        ScreenShown::Camera(name) => vec![
            source(SourceKind::Camera),
            (CAMERA, SocketValue::Asset(name.clone())),
        ],
        ScreenShown::Video(path) => vec![source(SourceKind::Video), (VIDEO, asset(path))],
        ScreenShown::Picture(path) => vec![source(SourceKind::Image), (IMAGE, asset(path))],
    }
}

impl Animator {
    fn surface_of(
        &self,
        item: &str,
        names: &[String],
        screens: &[ItemScreen],
        wanted: Option<&str>,
    ) -> Result<usize, ServeError> {
        if let Some(wanted) = wanted {
            return names.iter().position(|name| name == wanted).ok_or_else(|| {
                ServeError::Refused(unknown("surface", wanted, names.iter().map(String::as_str)))
            });
        }
        let only = |found: Vec<usize>| match found.as_slice() {
            [one] => Some(*one),
            _ => None,
        };
        let shown = || {
            names
                .iter()
                .enumerate()
                .filter(|(_, name)| screens.iter().any(|screen| screen.surface == **name))
                .map(|(index, _)| index)
                .collect::<Vec<usize>>()
        };
        let named = || {
            names
                .iter()
                .enumerate()
                .filter(|(_, name)| SurfaceRole::guess(name) == Some(SurfaceRole::Screen))
                .map(|(index, _)| index)
                .collect::<Vec<usize>>()
        };
        only((0..names.len()).collect())
            .or_else(|| only(shown()))
            .or_else(|| only(named()))
            .ok_or_else(|| ServeError::WhichSurface {
                item: item.to_owned(),
                surfaces: names.join(", "),
            })
    }

    fn display_of(
        &self,
        shown: &ScreenShown,
        media: &BTreeMap<PathBuf, Media>,
    ) -> Result<Display, ServeError> {
        Ok(match shown {
            ScreenShown::Off => Display {
                source: Source::Off,
                ..mirror_display()
            },
            ScreenShown::Mirror => mirror_display(),
            ScreenShown::Camera(name) => camera_display(name.clone()),
            ScreenShown::Video(path) | ScreenShown::Picture(path) => {
                self.media_display(media_of(media, path)?)
            }
        })
    }

    pub(super) fn show_screen(
        &mut self,
        item: &str,
        change: &ScreenChange,
        media: &BTreeMap<PathBuf, Media>,
    ) -> Outcome {
        let role = self.item_called(item)?;
        let prop = self.prop_in(role, item)?;
        if let Some(ScreenShown::Camera(name)) = &change.shown {
            self.camera_item(name)?;
        }
        let names: Vec<String> = prop
            .model
            .materials
            .iter()
            .map(|material| material.name.clone())
            .collect();
        let screens = self.item_screens(role);
        let surface = self.surface_of(item, &names, &screens, change.surface.as_deref())?;
        let on_surface = |screens: Vec<ItemScreen>| {
            screens
                .into_iter()
                .find(|screen| screen.surface == names[surface])
        };
        let standing = on_surface(screens);
        match (&change.shown, &standing) {
            (Some(ScreenShown::Off), Some(screen)) => {
                self.stop_screen(role, &screen.key);
                return Ok(Json::Null);
            }
            (Some(ScreenShown::Off) | None, None) => {
                return Err(ServeError::NoScreen {
                    item: item.to_owned(),
                    surface: names[surface].clone(),
                });
            }
            (Some(shown), Some(screen)) if *shown != ScreenShown::Mirror => {
                self.set_screen(&screen.key, &screen.shown.node, source_sockets(shown));
            }
            (Some(shown), _) => {
                let display = self.display_of(shown, media)?;
                self.dress_surfaces(Name::new(&prop.name), &[surface as u32], &display);
            }
            (None, Some(_)) => {}
        }
        let Some(screen) = on_surface(self.item_screens(role)) else {
            return Ok(Json::Null);
        };
        let start = match (&change.shown, change.start) {
            (_, Some(start)) => Some(start),
            (Some(ScreenShown::Video(_)), None) => Some(self.transport.frame()),
            _ => None,
        };
        let sockets: Vec<(&'static str, SocketValue)> = [
            start.map(|start| (START, number(start as f32))),
            change.speed.map(|speed| (SPEED, number(speed))),
            change
                .looping
                .map(|looping| (LOOP, number(f32::from(u8::from(looping))))),
            change.fit.map(|fit| (FIT, number(fit.option() as f32))),
            change
                .brightness
                .map(|brightness| (BRIGHTNESS, number(brightness))),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !sockets.is_empty() {
            self.set_screen(&screen.key, &screen.shown.node, sockets);
        }
        if let Some(ScreenShown::Video(path)) = &change.shown
            && let MediaKind::Video {
                sound: Some(length),
            } = media_of(media, path)?.kind
        {
            let at = f64::from(start.unwrap_or_default()) / f64::from(FRAMES_PER_SECOND);
            self.add_sound_clip_from(path.clone(), length, None, at);
        }
        Ok(json!({ "surface": names[surface] }))
    }
}
