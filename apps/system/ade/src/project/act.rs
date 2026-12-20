use rikka_app::prelude::*;

use crate::project::state::Project;
use crate::setup::Setup;
use crate::workbench::Core;

pub(crate) fn dispose(value: impl Send + 'static) {
    spawn_blocking(move || drop(value), |(): ()| skip_view());
}

pub(crate) fn act(act: impl Fn(&mut Project) + 'static) -> impl Fn(&mut Project) + 'static {
    move |project: &mut Project| {
        act(project);
        project.settle();
    }
}

pub(crate) fn given<A: 'static>(
    act: impl Fn(&mut Project, A) + 'static,
) -> impl Fn(&mut Project, A) + 'static {
    move |project: &mut Project, given: A| {
        act(project, given);
        project.settle();
    }
}

pub(crate) fn with_setup(
    act: impl Fn(&mut Project, &mut Setup) + 'static,
) -> impl Fn(&mut Core) + 'static {
    move |core: &mut Core| {
        core.work_here(&act);
    }
}

pub(crate) fn given_with_setup<A: 'static>(
    act: impl Fn(&mut Project, &mut Setup, A) + 'static,
) -> impl Fn(&mut Core, A) + 'static {
    move |core: &mut Core, given: A| {
        core.work_here(|project, setup| act(project, setup, given));
    }
}
