use std::collections::BTreeMap;

use crate::document::{Expression, Role, Suppression, Viseme};
use crate::key::Key;

const ON: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Suppressed {
    Blink,
    LookAt,
    Mouth,
}

fn suppressed_as(expression: &Expression) -> Option<Suppressed> {
    expression.roles.iter().find_map(|role| match role {
        Role::Vrm { preset } => match preset.as_str() {
            "blink" | "blinkLeft" | "blinkRight" => Some(Suppressed::Blink),
            "lookUp" | "lookDown" | "lookLeft" | "lookRight" => Some(Suppressed::LookAt),
            "aa" | "ih" | "ou" | "ee" | "oh" => Some(Suppressed::Mouth),
            _ => None,
        },
        Role::Viseme { sound } => (*sound != Viseme::Sil).then_some(Suppressed::Mouth),
        Role::Mmd { .. } | Role::Unified { .. } => None,
    })
}

pub(crate) fn expand(expressions: &[Expression], asked: &BTreeMap<Key, f32>) -> BTreeMap<Key, f32> {
    let weights: Vec<f32> = expressions
        .iter()
        .map(|expression| {
            let weight = asked.get(&expression.key).copied().unwrap_or(0.0);
            match expression.binary {
                true => f32::from(weight > ON),
                false => weight,
            }
        })
        .collect();
    let remaining = |kind: Suppressed| {
        expressions
            .iter()
            .zip(&weights)
            .map(|(expression, &weight)| {
                let suppression = match kind {
                    Suppressed::Blink => expression.blink,
                    Suppressed::LookAt => expression.look_at,
                    Suppressed::Mouth => expression.mouth,
                };
                match suppression {
                    Suppression::None => 1.0,
                    Suppression::Block => 1.0 - f32::from(weight > 0.0),
                    Suppression::Blend => 1.0 - weight.clamp(0.0, 1.0),
                }
            })
            .fold(1.0, f32::min)
    };
    let (blink, look_at, mouth) = (
        remaining(Suppressed::Blink),
        remaining(Suppressed::LookAt),
        remaining(Suppressed::Mouth),
    );
    let mut strengths = BTreeMap::new();
    for (expression, weight) in expressions.iter().zip(weights) {
        let factor = match suppressed_as(expression) {
            Some(Suppressed::Blink) => blink,
            Some(Suppressed::LookAt) => look_at,
            Some(Suppressed::Mouth) => mouth,
            None => 1.0,
        };
        let mut waiting = vec![(expression, weight * factor, 0)];
        while let Some((expression, weight, depth)) = waiting.pop() {
            if weight == 0.0 || depth > expressions.len() {
                continue;
            }
            *strengths.entry(expression.key.clone()).or_default() += weight;
            for bind in &expression.expressions {
                if let Some(included) = expressions.iter().find(|held| held.key == bind.expression)
                {
                    waiting.push((included, weight * bind.weight, depth + 1));
                }
            }
        }
    }
    strengths
}
