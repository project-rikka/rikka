use rikka_nix::{AttrPath, Document, Expr, Set};
use rikka_settings::{Scope, Source, Value};

use crate::survey::{Setting, SettingId, Survey};

const USERS: [&str; 2] = ["rikka", "users"];

const SETTINGS: &str = "settings";

#[derive(Clone, Debug, PartialEq)]
pub struct Declared {
    pub id: SettingId,
    pub value: Expr,
}

pub fn declare_changes(
    document: &mut Document,
    user: &str,
    survey: &Survey,
) -> rikka_nix::Result<usize> {
    let mut declared = 0;
    for setting in survey.changed() {
        let Some(value) = &setting.user else {
            continue;
        };
        document.set(path(user, setting)?, expr(value))?;
        declared += 1;
    }
    Ok(declared)
}

pub fn declared_in(
    document: &Document,
    user: &str,
    survey: &Survey,
) -> rikka_nix::Result<Vec<Declared>> {
    let mut declared = Vec::new();
    for setting in survey.settings() {
        if let Some(value) = document.get::<Expr>(path(user, setting)?)? {
            declared.push(Declared {
                id: setting.id.clone(),
                value,
            });
        }
    }
    Ok(declared)
}

pub fn hiding<'a>(
    survey: &'a Survey,
    declared: &'a [Declared],
) -> impl Iterator<Item = &'a SettingId> + 'a {
    declared.iter().filter_map(|declared| {
        let setting = survey.find(&declared.id)?;
        let in_effect = setting.beneath_source == Source::Declared(Scope::User)
            && expr(&setting.beneath) == declared.value;
        (in_effect && setting.user.is_some()).then_some(&setting.id)
    })
}

fn path(user: &str, setting: &Setting) -> rikka_nix::Result<AttrPath> {
    let mut segments: Vec<&str> = USERS.to_vec();
    segments.extend([user, SETTINGS, setting.id.domain.as_str()]);
    segments.extend(setting.instance.as_deref());
    segments.push(&setting.key);
    Ok(AttrPath::new(segments)?)
}

fn expr(value: &Value) -> Expr {
    match value {
        Value::Bool(value) => Expr::Bool(*value),
        Value::Int(value) => Expr::Int(*value),
        Value::Float(value) => Expr::Float(*value),
        Value::String(value) => Expr::String(value.clone()),
        Value::List(items) => Expr::List(items.iter().map(expr).collect()),
        Value::Table(values) => Expr::Set(values.iter().fold(Set::new(), |set, (name, value)| {
            set.bind(vec![name.clone()], expr(value))
        })),
    }
}
