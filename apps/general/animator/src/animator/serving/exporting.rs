use std::path::Path;

use animator_assistant::{ExportRequest, ExportSpan, MotionExport, VideoExport};
use animator_export::{
    Encoding, Export, FRAME_RATES, Job, PROJECTIONS, Phase, Summary, Target as Medium, named,
};
use rikka_tool::{Advance, Reply};
use rikka_video::{Container, RateMode, SoundFormat};
use serde_json::json;

use super::{Answer, ServeError};
use crate::animator::Animator;
use crate::animator::motion_export::{Exported, Target, Written};

const SCENE: &str = "scene";

fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn exported(summary: &Summary) -> Reply {
    let mut said = format!(
        "Exported to {}: {:.2} s",
        summary.path.display(),
        summary.duration.as_secs_f64()
    );
    if summary.backend.is_some() {
        said.push_str(&format!(
            ", {} frames, {}",
            summary.frames,
            match summary.sound {
                true => "with sound",
                false => "silent",
            }
        ));
    }
    if summary.undecodable > 0 {
        said.push_str(&format!(
            "; {} sounds could not be decoded and are silent",
            summary.undecodable
        ));
    }
    said.push('.');
    Reply::new(said)
}

impl Animator {
    pub(super) fn export_for_tool(&mut self, request: ExportRequest, answer: Answer) {
        if let Err(error) = self.settled() {
            return answer.send(Err(error));
        }
        let (path, export) = match request {
            ExportRequest::Motion(motion) => return self.export_motion_for_tool(motion, answer),
            ExportRequest::Picture { path, frame, view } => {
                return self.write_picture(path, frame, view, answer);
            }
            ExportRequest::Video(video) => {
                let export = self.video_export(&video);
                (video.path, export)
            }
            ExportRequest::Sound { path, span } => {
                let export = self.sound_export(&path, span);
                (path, export)
            }
        };
        let started = export.and_then(|export| {
            if self.transport.is_playing() {
                self.transport.pause();
            }
            self.start_job(export, path).map_err(ServeError::from)
        });
        match started {
            Ok(()) => self.exporter = Some(answer),
            Err(error) => answer.send(Err(error)),
        }
    }

    fn span_of(&self, span: ExportSpan) -> Result<(u32, u32), ServeError> {
        let last = self.transport.last_frame();
        let first = span.from.unwrap_or(0);
        let end = span.to.unwrap_or(last);
        match first <= end {
            true => Ok((first, end)),
            false => Err(ServeError::PastEnd { from: first, last }),
        }
    }

    fn video_export(&self, video: &VideoExport) -> Result<Export, ServeError> {
        if self.cast.figures().is_empty() && self.cast.props().next().is_none() {
            return Err(ServeError::NothingToFilm);
        }
        let mut encoding = Encoding {
            target: Medium::Video,
            container: match extension_of(&video.path).as_str() {
                "mov" => Container::Mov,
                "mkv" => Container::Mkv,
                _ => Container::Mp4,
            },
            ..*self.output.encoding()
        };
        if let Some(quality) = video.quality {
            encoding.rate = RateMode::Quality;
            encoding.quality = quality;
        }
        if let Some(sound) = video.sound {
            encoding.sound = sound;
        }
        if let Some(fps) = &video.fps {
            encoding.frame_rate = named(&FRAME_RATES, fps).ok_or_else(|| {
                ServeError::Refused(rikka_assist_steps::unknown(
                    "frame rate",
                    fps,
                    FRAME_RATES.map(|(_, name)| name),
                ))
            })?;
        }
        let panorama = match &video.projection {
            None => None,
            Some(name) => named(&PROJECTIONS, name).ok_or_else(|| {
                ServeError::Refused(rikka_assist_steps::unknown(
                    "projection",
                    name,
                    PROJECTIONS.map(|(_, name)| name),
                ))
            })?,
        };
        if panorama.is_some() && !encoding.container.holds_spherical() {
            return Err(ServeError::NoSpherical {
                extension: encoding.container.extension(),
            });
        }
        let projection = self.output.projection().choose(panorama);
        let size = self.output.resolution();
        let resolution = projection.resolution().unwrap_or(size);
        if !resolution.is_even() {
            return Err(ServeError::OddSize {
                width: size.width(),
                height: size.height(),
            });
        }
        let (first, last) = self.span_of(video.span)?;
        Ok(Export {
            resolution,
            encoding,
            first,
            last,
            sphere: projection.sphere(),
        })
    }

    fn sound_export(&self, path: &Path, span: ExportSpan) -> Result<Export, ServeError> {
        if self.cast.sound().is_empty() {
            return Err(ServeError::NoSound);
        }
        let (first, last) = self.span_of(span)?;
        Ok(Export {
            resolution: self.output.resolution(),
            encoding: Encoding {
                target: Medium::Audio,
                sound_format: match extension_of(path).as_str() {
                    "m4a" => SoundFormat::Aac,
                    _ => SoundFormat::Wav,
                },
                ..*self.output.encoding()
            },
            first,
            last,
            sphere: None,
        })
    }

    pub(in crate::animator) fn tell_exporter(&mut self) {
        let Some(answer) = self.exporter.take() else {
            return;
        };
        let Some(job) = &mut self.job else {
            return answer.send(Err(ServeError::Cancelled));
        };
        if answer.is_unheard() && job.can_cancel() {
            job.cancel();
        }
        let result = match job.phase() {
            Phase::Done(summary) => Ok(exported(summary)),
            Phase::Failed(error) => Err(ServeError::ExportFailed(animator_ui::error_chain(error))),
            phase => {
                let message = match phase {
                    Phase::Preparing => "Preparing",
                    Phase::Finishing => "Finishing the file",
                    _ => "Rendering",
                };
                answer.progress().report(
                    Advance::new(job.frames() as f64, job.total() as f64).with_message(message),
                );
                self.exporter = Some(answer);
                return;
            }
        };
        self.job = self.job.take().filter(|job| !Job::is_over(job));
        answer.send(result);
    }

    fn export_motion_for_tool(&mut self, motion: MotionExport, answer: Answer) {
        let chosen = self.motion_target(&motion);
        let (target, format) = match chosen {
            Ok(chosen) => chosen,
            Err(error) => return answer.send(Err(error)),
        };
        self.write_motion(
            target,
            format,
            motion.meshes,
            motion.path,
            move |_: &mut Animator, written: Result<Written, ServeError>| {
                let result = written.map(|written| {
                    Reply::json(&json!({
                        "written": written.path,
                        "notes": written.warnings,
                    }))
                });
                answer.send(result);
            },
        );
    }

    fn motion_target(&self, motion: &MotionExport) -> Result<(Target, Exported), ServeError> {
        let target = match motion.subject.as_str() {
            SCENE if self.can_export_motion() => Target::Scene,
            name => Target::Subject(self.subject_called(name)?),
        };
        let format = Exported::named(&motion.format).ok_or_else(|| {
            ServeError::Refused(rikka_assist_steps::unknown(
                "format",
                &motion.format,
                animator_assistant::EXPORT_FORMATS,
            ))
        })?;
        if target == Target::Scene && format == Exported::Rikka {
            return Err(ServeError::SceneAsMotion);
        }
        let kind = self
            .piece_kind(target)
            .ok_or_else(|| ServeError::NothingToExport {
                subject: motion.subject.clone(),
            })?;
        format
            .holds(kind)
            .map_err(|reason| ServeError::UnsupportedFormat {
                format: motion.format.clone(),
                subject: motion.subject.clone(),
                reason,
            })?;
        Ok((target, format))
    }
}
