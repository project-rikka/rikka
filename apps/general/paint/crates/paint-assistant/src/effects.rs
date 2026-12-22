use rikka_assist_steps::{Parsed, unknown};
use rikka_image_edit::{
    AutoColor, AutoContrast, AutoLevels, Desaturate, Equalize, FindEdges, Invert, Operation,
    Recipe, Sepia, Step,
};
use rikka_prompt::listed;
use serde_json::{Map, Value as Json};

const DESATURATIONS: [(&str, Desaturate); 3] = [
    ("lightness", Desaturate::Lightness),
    ("luminosity", Desaturate::Luminosity),
    ("average", Desaturate::Average),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direct {
    AutoLevels,
    AutoContrast,
    AutoColor,
    Equalize,
    Invert,
    Desaturate,
    Sepia,
    FindEdges,
}

impl Direct {
    const ALL: [(&'static str, Direct); 8] = [
        ("auto_levels", Direct::AutoLevels),
        ("auto_contrast", Direct::AutoContrast),
        ("auto_color", Direct::AutoColor),
        ("equalize", Direct::Equalize),
        ("invert", Direct::Invert),
        ("desaturate", Direct::Desaturate),
        ("sepia", Direct::Sepia),
        ("find_edges", Direct::FindEdges),
    ];

    fn operation(self, params: &Map<String, Json>) -> Parsed<Operation> {
        let method = match (self, params.iter().next()) {
            (_, None) => DESATURATIONS[0].1,
            (Direct::Desaturate, Some((name, value))) if name == "method" && params.len() == 1 => {
                let requested = value.as_str().unwrap_or_default();
                DESATURATIONS
                    .iter()
                    .find(|(known, _)| *known == requested)
                    .map(|(_, method)| *method)
                    .ok_or_else(|| {
                        format!(
                            "method is {value}; use {}",
                            listed(DESATURATIONS.iter().map(|(name, _)| *name))
                        )
                    })?
            }
            (Direct::Desaturate, Some((name, _))) => {
                return Err(format!("`desaturate` takes only `method`, not `{name}`"));
            }
            (_, Some((name, _))) => {
                return Err(format!("this effect takes no `params`, not `{name}`"));
            }
        };
        Ok(match self {
            Direct::AutoLevels => AutoLevels::new().into(),
            Direct::AutoContrast => AutoContrast::new().into(),
            Direct::AutoColor => AutoColor::new().into(),
            Direct::Equalize => Equalize.into(),
            Direct::Invert => Invert.into(),
            Direct::Desaturate => method.into(),
            Direct::Sepia => Sepia::new().into(),
            Direct::FindEdges => FindEdges.into(),
        })
    }
}

pub(crate) fn names() -> Vec<&'static str> {
    Direct::ALL
        .iter()
        .map(|(name, _)| *name)
        .chain(rikka_assist_effects::names())
        .collect()
}

pub(crate) fn adjustment(effect: &str, params: Map<String, Json>) -> Parsed<Recipe> {
    if let Some((_, direct)) = Direct::ALL.iter().find(|(name, _)| *name == effect) {
        return Ok(Recipe::new().then(Step::new(direct.operation(&params)?)));
    }
    let kind =
        rikka_assist_effects::find(effect).ok_or_else(|| unknown("effect", effect, names()))?;
    let recipe = rikka_assist_effects::effect(kind, params)?.recipe();
    match recipe.is_empty() {
        true => Err(format!("`{effect}` changes nothing with these parameters")),
        false => Ok(recipe),
    }
}

pub(crate) fn table() -> String {
    format!(
        "- {}; `desaturate` takes `method` {} =lightness\n{}",
        listed(Direct::ALL.iter().map(|(name, _)| *name)),
        DESATURATIONS
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<&str>>()
            .join("|"),
        rikka_assist_effects::table()
    )
}
