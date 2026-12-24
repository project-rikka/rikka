use std::collections::VecDeque;

use animator_assistant::{ImportFile, ImportRole};
use animator_cast::Subject;
use rikka_model::ModelFile;
use rikka_tool::{Advance, Reply};
use serde_json::{Value as Json, json};

use super::{Answer, ServeError, round};
use crate::animator::{Animator, Batch, is_scene};
use crate::arrival::{Arrival, Arriving, Choice, Package, Placement, Rejection, Settled, Usage};
use crate::wording;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Landed {
    Figure,
    Item,
    Motion,
    CameraMotion,
    Sound,
    Board,
    Look,
    Liquid,
    Wind,
    Placement,
}

impl Landed {
    fn of(arrival: &Arrival) -> Option<Landed> {
        Some(match arrival {
            Arrival::Figure { .. } => Landed::Figure,
            Arrival::Prop { .. } => Landed::Item,
            Arrival::Motion { .. } | Arrival::PropMotion { .. } => Landed::Motion,
            Arrival::Camera { .. } => Landed::CameraMotion,
            Arrival::Sound { .. } | Arrival::SoundTrack(_) => Landed::Sound,
            Arrival::Media(_) => Landed::Board,
            Arrival::Look(_) => Landed::Look,
            Arrival::Emitter { .. } => Landed::Liquid,
            Arrival::Wind(_) => Landed::Wind,
            Arrival::Placed { .. } => Landed::Placement,
            Arrival::Choose(_) | Arrival::Pick(_) | Arrival::Rejected { .. } => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Landed::Figure => "figure",
            Landed::Item => "item",
            Landed::Motion => "motion",
            Landed::CameraMotion => "camera motion",
            Landed::Sound => "sound",
            Landed::Board => "board",
            Landed::Look => "look",
            Landed::Liquid => "liquid",
            Landed::Wind => "wind",
            Landed::Placement => "placement",
        }
    }
}

#[derive(Debug)]
pub(crate) struct Importing {
    files: VecDeque<ImportFile>,
    file: ImportFile,
    total: usize,
    figure: Option<Subject>,
    settled: bool,
    group: u64,
    arrived: Vec<Json>,
    refused: Vec<String>,
    answer: Answer,
}

impl Importing {
    fn file_name(&self) -> String {
        rikka_format::display_file_name(&self.file.path)
    }

    fn refuse(&mut self, reason: impl std::fmt::Display) {
        let said = format!("{}: {reason}", self.file_name());
        self.refused.push(said);
    }
}

fn placement(role: Option<ImportRole>) -> Placement {
    match role {
        Some(ImportRole::Stage) => Placement::Stage,
        Some(ImportRole::Accessory) => Placement::Accessory,
        Some(ImportRole::Figure | ImportRole::Motion) | None => Placement::Figure,
    }
}

fn members(package: &Package) -> String {
    let names: Vec<&str> = package
        .members
        .iter()
        .map(|member| member.name.as_str())
        .collect();
    format!(
        "it holds several models; give one as `member`: {}",
        names.join(", ")
    )
}

fn clips(choice: &Choice) -> String {
    let clips: Vec<String> = choice
        .clips
        .iter()
        .enumerate()
        .map(|(index, clip)| format!("{index} \"{}\" ({:.1} s)", clip.name, clip.seconds))
        .collect();
    let uses = match choice.figure {
        true => "give `as` (`figure`, `stage`, `accessory` or `motion`) and the `clip` to play",
        false => "give the `clip`",
    };
    format!("it holds {}; {uses}", clips.join(", "))
}

fn usage(file: &ImportFile, choice: &Choice) -> Option<Usage> {
    let only = (choice.clips.len() == 1).then_some(0);
    match file.role {
        Some(ImportRole::Figure) if choice.figure => Some(Usage::Figure { clip: file.clip }),
        Some(ImportRole::Motion) => Some(Usage::Motion {
            clip: file.clip.or(only)?,
        }),
        None if !choice.figure => Some(Usage::Motion { clip: file.clip? }),
        _ => None,
    }
}

impl Animator {
    pub(super) fn import(&mut self, files: Vec<ImportFile>, answer: Answer) {
        if let Err(error) = self.settled() {
            return answer.send(Err(error));
        }
        let mut files = VecDeque::from(files);
        let total = files.len();
        let Some(file) = files.pop_front() else {
            return;
        };
        let importing = Importing {
            files,
            file,
            total,
            figure: None,
            settled: false,
            group: self.fresh_undo_group(),
            arrived: Vec::new(),
            refused: Vec::new(),
            answer,
        };
        self.start_import(importing);
    }

    fn start_import(&mut self, mut importing: Importing) {
        let done = importing.total - importing.files.len() - 1;
        importing.answer.progress().report(
            Advance::new(done as f64, importing.total as f64).with_message(importing.file_name()),
        );
        match self.import_target(&importing) {
            Ok(subject) => self.load_import(importing, subject),
            Err(error) => {
                importing.refuse(error);
                self.next_import(importing);
            }
        }
    }

    fn next_import(&mut self, mut importing: Importing) {
        match importing.files.pop_front() {
            Some(file) => {
                importing.file = file;
                importing.settled = false;
                self.start_import(importing);
            }
            None => self.end_import(importing),
        }
    }

    fn import_target(&self, importing: &Importing) -> Result<Subject, ServeError> {
        if is_scene(&importing.file.path) {
            return Err(ServeError::Refused(
                "it is a whole scene; use Open".to_owned(),
            ));
        }
        if let Some(onto) = &importing.file.onto {
            return self.subject_called(onto);
        }
        let only = match self.cast.figures() {
            [figure] => Some(Subject::Figure(figure.id)),
            _ => None,
        };
        Ok(importing.figure.or(only).unwrap_or(Subject::Camera))
    }

    fn load_import(&mut self, importing: Importing, onto: Subject) {
        let file = &importing.file;
        let arriving = match &file.member {
            Some(member) => Arriving::Models(vec![
                ModelFile::new(file.path.clone()).with_member(member.clone()),
            ]),
            None => Arriving::Files(vec![file.path.clone()]),
        };
        let placement = placement(file.role);
        self.choose_subject(onto);
        self.queue_import(arriving, placement, importing);
    }

    fn queue_import(&mut self, arriving: Arriving, placement: Placement, importing: Importing) {
        self.loading.queue.push_front(Batch {
            arriving,
            placement,
            asked: Some(Box::new(importing)),
        });
        self.next_load();
    }

    pub(in crate::animator) fn land_import(
        &mut self,
        importing: Importing,
        arrivals: Vec<Arrival>,
    ) {
        let answer = self.catching_up(importing.answer);
        let mut importing = Importing {
            answer,
            ..importing
        };
        let filming = arrivals.iter().any(|arrival| {
            matches!(
                arrival,
                Arrival::Rejected {
                    rejection: Rejection::NeedsCamera,
                    ..
                }
            )
        });
        if filming && importing.file.onto.is_none() && !importing.settled {
            importing.settled = true;
            return self.load_import(importing, Subject::Camera);
        }
        for arrival in arrivals {
            match arrival {
                Arrival::Choose(choice) => match usage(&importing.file, &choice) {
                    Some(usage) => {
                        let settled = Settled {
                            file: choice.file,
                            model: choice.model,
                            usage,
                        };
                        return self.queue_import(
                            Arriving::Settled(settled),
                            Placement::Figure,
                            importing,
                        );
                    }
                    None => importing.refuse(clips(&choice)),
                },
                Arrival::Pick(package) => importing.refuse(members(&package)),
                Arrival::Rejected { file, rejection } => {
                    let reason = match rejection {
                        Rejection::NeedsFigure => {
                            "it moves a figure; name it with `onto`, or bring one in first"
                                .to_owned()
                        }
                        rejection => wording::rejection(&file, &rejection).to_string(),
                    };
                    importing.refuse(reason);
                }
                Arrival::Figure { .. } if importing.file.role == Some(ImportRole::Motion) => {
                    importing.refuse("it is a model without motion");
                }
                arrival => self.settle_import(&mut importing, arrival),
            }
        }
        self.note_seen();
        self.next_import(importing);
    }

    fn settle_import(&mut self, importing: &mut Importing, arrival: Arrival) {
        let Some(kind) = Landed::of(&arrival) else {
            return;
        };
        let notice = self.notice.take();
        self.in_group(Some(importing.group), |animator| animator.land(arrival));
        if let Some(refusal) = std::mem::replace(&mut self.notice, notice) {
            return importing.refuse(refusal);
        }
        let subject = match kind {
            Landed::Sound => self
                .cast
                .sound()
                .tracks()
                .last()
                .map(|track| Subject::Sound(track.id())),
            Landed::CameraMotion => Some(Subject::Camera),
            Landed::Look => Some(Subject::Look),
            Landed::Wind => Some(Subject::Wind),
            _ => self.subject,
        };
        let mut landed = json!({
            "file": importing.file_name(),
            "became": kind.name(),
            "subject": subject.and_then(|subject| self.subject_named(subject)),
        });
        if let Some(Subject::Figure(id)) = subject
            && let Some(figure) = self.cast.figure(id)
        {
            importing.figure = subject;
            let bounds = figure.model.bounds();
            landed["humanoid"] = json!(figure.is_human());
            landed["height"] = round(bounds.max.y - bounds.min.y);
            if figure.has_motion() {
                landed["lastFrame"] = json!(figure.last_key());
            }
        }
        importing.arrived.push(landed);
    }

    fn end_import(&mut self, importing: Importing) {
        let Importing {
            group,
            arrived,
            refused,
            answer,
            ..
        } = importing;
        self.refresh();
        if arrived.is_empty() {
            return answer.send(Err(ServeError::NothingArrived(refused.join("; "))));
        }
        let files: Vec<String> = arrived
            .iter()
            .filter_map(|landed| landed["file"].as_str().map(str::to_owned))
            .collect();
        self.history
            .name(group, format!("Import {}", files.join(", ")));
        let report = json!({
            "arrived": arrived,
            "refused": refused,
            "lastFrame": self.transport.last_frame(),
        });
        answer.send(Ok(Reply::json(&report)));
    }
}
