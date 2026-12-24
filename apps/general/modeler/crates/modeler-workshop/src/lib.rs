//! Carries out what an agent orders, one order after another on a thread of its own, and shows
//! whoever watches how the model stands.

mod describe;
mod difference;
mod edit;
mod files;
mod history;
mod line;
mod measure;
mod merge;
mod reference;
mod view;
mod workshop;

pub use line::{Base, Line, Made, Standing, Ticket};
pub use modeler_project::{Author, Entry, VersionId};
pub use workshop::{Shown, Workshop};

type Told<T> = Result<T, String>;

fn words(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn millimetres(metres: f32) -> String {
    format!("{:.1} mm", metres * 1000.0)
}

fn place(at: glam::Vec3) -> String {
    format!("[{:.3}, {:.3}, {:.3}]", at.x, at.y, at.z)
}

fn listed(names: impl IntoIterator<Item = impl ToString>) -> String {
    let names: Vec<String> = names.into_iter().map(|name| name.to_string()).collect();
    match names.is_empty() {
        true => "none".to_owned(),
        false => names.join(", "),
    }
}
