#[derive(Clone, Debug)]
pub enum Report {
    Title(String),
    ResetTitle,
    Exited,
}
