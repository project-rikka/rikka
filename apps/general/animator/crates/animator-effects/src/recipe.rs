use std::collections::HashMap;
use std::sync::OnceLock;

use animator_look::shared_library;
use rikka_shader_graph::{Builder, GraphKind, Wire};
use rikka_shader_presets::layers::{Control, Layer, Wires};

use crate::catalog;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    Light,
    Color,
    Blur,
    Lens,
    Film,
    Stylize,
    Detail,
    Motion,
    Sky,
    Lighting,
    Weather,
    Render,
    Stage,
    Shading,
    Edge,
    Surface,
    Print,
}

impl Family {
    pub const ALL: [Self; 17] = [
        Self::Light,
        Self::Color,
        Self::Blur,
        Self::Lens,
        Self::Film,
        Self::Stylize,
        Self::Detail,
        Self::Motion,
        Self::Sky,
        Self::Lighting,
        Self::Weather,
        Self::Render,
        Self::Stage,
        Self::Shading,
        Self::Edge,
        Self::Surface,
        Self::Print,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Color => "color",
            Self::Blur => "blur",
            Self::Lens => "lens",
            Self::Film => "film",
            Self::Stylize => "stylize",
            Self::Detail => "detail",
            Self::Motion => "motion",
            Self::Sky => "sky",
            Self::Lighting => "lighting",
            Self::Weather => "weather",
            Self::Render => "render",
            Self::Stage => "stage",
            Self::Shading => "shading",
            Self::Edge => "edge",
            Self::Surface => "surface",
            Self::Print => "print",
        }
    }

    pub fn graph(self) -> GraphKind {
        match self {
            Self::Light
            | Self::Color
            | Self::Blur
            | Self::Lens
            | Self::Film
            | Self::Stylize
            | Self::Detail
            | Self::Motion => GraphKind::Composite,
            Self::Sky | Self::Lighting | Self::Weather | Self::Render | Self::Stage => {
                GraphKind::World
            }
            Self::Shading | Self::Edge | Self::Surface | Self::Print => GraphKind::Material,
        }
    }

    pub fn of(graph: GraphKind) -> impl Iterator<Item = Self> {
        Self::ALL
            .into_iter()
            .filter(move |family| family.graph() == graph)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Scene,
    Tone,
    Display,
    Port(&'static str),
    Base,
    Layer,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Composed {
    pub(crate) controls: &'static [Control],
    pub(crate) build: fn(&mut Builder<'_>, &Wires, Wire) -> Wire,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Build {
    Filter(&'static str),
    Composed(Composed),
    Record(&'static str),
    Shading,
    Layer(&'static Layer),
}

#[derive(Clone, Debug)]
pub struct Recipe {
    pub id: &'static str,
    pub title: &'static str,
    pub family: Family,
    pub section: Section,
    pub primary: Vec<&'static str>,
    pub(crate) build: Build,
}

impl Recipe {
    pub fn graph(&self) -> GraphKind {
        self.family.graph()
    }

    pub fn title_key(&self) -> String {
        format!("animator.effect.{}.{}.title", self.graph().name(), self.id)
    }

    pub fn summary_key(&self) -> String {
        format!(
            "animator.effect.{}.{}.summary",
            self.graph().name(),
            self.id
        )
    }

    pub fn node(&self) -> Option<&'static str> {
        match self.build {
            Build::Filter(node) | Build::Record(node) => Some(node),
            Build::Composed(_) | Build::Shading | Build::Layer(_) => None,
        }
    }

    pub fn is_base(&self) -> bool {
        self.section == Section::Base
    }
}

pub fn control_key(name: &str) -> String {
    format!("animator.effect.control.{}", name.replace('.', "_"))
}

pub fn option_key(option: &str) -> String {
    format!("animator.effect.option.{option}")
}

pub fn family_key(family: Family) -> String {
    format!("animator.effect.family.{}", family.name())
}

struct Table {
    recipes: Vec<Recipe>,
    by_id: HashMap<(GraphKind, &'static str), usize>,
    by_node: HashMap<&'static str, usize>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let recipes = catalog::recipes(shared_library());
        let by_id = recipes
            .iter()
            .enumerate()
            .map(|(at, recipe)| ((recipe.graph(), recipe.id), at))
            .collect();
        let by_node = recipes
            .iter()
            .enumerate()
            .filter_map(|(at, recipe)| Some((recipe.node()?, at)))
            .collect();
        Table {
            recipes,
            by_id,
            by_node,
        }
    })
}

pub fn recipes() -> &'static [Recipe] {
    &table().recipes
}

pub fn recipe(graph: GraphKind, id: &str) -> Option<&'static Recipe> {
    let table = table();
    table.by_id.get(&(graph, id)).map(|at| &table.recipes[*at])
}

pub(crate) fn of_node(node: &str) -> Option<&'static Recipe> {
    let table = table();
    table.by_node.get(node).map(|at| &table.recipes[*at])
}
