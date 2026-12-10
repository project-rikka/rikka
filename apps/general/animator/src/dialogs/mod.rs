mod export;
mod import;
mod mmd;
mod motion;
mod package;
mod progress;
mod recovery;
mod relink;
mod size;

use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::animator::Animator;
use crate::output::Sheet;

pub(crate) const STAGE: &str = "animator-stage";
const CAPTION_WIDTH: f32 = 96.0;

pub(crate) fn is_open(animator: &Animator) -> bool {
    animator.output().sheet().is_some()
        || animator.job().is_some()
        || animator.choosing().is_some()
        || animator.member_choice().is_some()
        || animator.motion_exporting().is_some()
        || animator.relinking().is_some()
        || animator.recovering().is_some()
        || animator.unsaved_prompt().is_some()
        || animator.mmd_dialog().is_some()
}

pub(crate) fn view(animator: &Animator) -> Vec<Element> {
    let mut layers = sheets(animator);
    if let Some(prompt) = animator.unsaved_prompt() {
        layers.extend(
            unsaved_prompt(&animator.scene_name(), prompt.is_saving(), Animator::answer)
                .keyed(("animator-unsaved", 0))
                .centered_on(STAGE)
                .with_scrim(),
        );
    }
    layers
}

fn sheets(animator: &Animator) -> Vec<Element> {
    if let Some(job) = animator.job() {
        return vec![outside(None), progress::sheet(job)];
    }
    match animator.output().sheet() {
        Some(Sheet::Size(sizing)) => vec![outside(Some(close())), size::sheet(sizing)],
        Some(Sheet::Export(exporting)) => {
            vec![
                outside(Some(close())),
                export::sheet(exporting, animator.transport().last_frame()),
            ]
        }
        None => {
            if let Some(exporting) = animator.motion_exporting() {
                return vec![
                    outside(Some(
                        (|animator: &mut Animator| animator.close_motion_export()).into_handler(),
                    )),
                    motion::sheet(animator, exporting),
                ];
            }
            if let Some(relinking) = animator.relinking() {
                return relink::sheet(relinking);
            }
            if let Some(stale) = animator.recovering() {
                return recovery::sheet(stale);
            }
            if let Some(choosing) = animator.choosing() {
                return vec![
                    outside(None),
                    import::sheet(choosing, animator.subject_figure(), animator.can_settle()),
                ];
            }
            if let Some(choice) = animator.member_choice() {
                return vec![outside(None), package::sheet(choice)];
            }
            match animator.mmd_dialog() {
                Some(dialog) => vec![
                    outside(Some(
                        (|animator: &mut Animator| animator.close_mmd_dialog()).into_handler(),
                    )),
                    mmd::sheet(animator, dialog),
                ],
                None => Vec::new(),
            }
        }
    }
}

fn close() -> Handler {
    (|animator: &mut Animator| animator.output_mut().close()).into_handler()
}

fn outside(dismiss: Option<Handler>) -> Element {
    Element::new(Outside { dismiss })
        .position(0.0, 0.0)
        .fill()
        .build()
}

struct Outside {
    dismiss: Option<Handler>,
}

impl Widget for Outside {
    type State = ();

    fn event(&self, _state: &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        if let Event::PointerPressed { .. } = event {
            ctx.set_handled();
            if let Some(dismiss) = &self.dismiss {
                ctx.call(dismiss, ());
            }
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.dismiss.is_some() == other.dismiss.is_some()
    }

    fn debug_name(&self) -> &'static str {
        "Outside"
    }
}

impl std::fmt::Debug for Outside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outside").finish_non_exhaustive()
    }
}

fn labelled(caption: Label, control: impl View) -> impl View {
    row! {
        text(caption).caption().muted().width(CAPTION_WIDTH).shrink(0.0);
        control;
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}
