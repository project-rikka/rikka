use glam::Vec3;
use rikka_humanoid::Anatomy;
use rikka_model_core::{Bounds, INFLUENCES, Model, NodeId};

use crate::asset::{Body, BodyVertex, ClothAsset, Piece, PieceKey, PieceKind};
use crate::budget::Budget;
use crate::build::clear;
use crate::cloth_settings::Role;
use crate::constraints::{ConstraintContext, build_constraints};
use crate::error::{Error, Result};
use crate::figure::Figure;
use crate::geometry::{Shell, is_proper};
use crate::key::VertexKey;
use crate::preset::Preset;
use crate::sheet::Sheet;
use crate::style::Style;

const GROWTH: f32 = 1.2;
const ROUNDS: usize = 16;
const LONGEST_OBSTACLE_EDGE: f32 = 0.1;
const NAME: &str = "garment";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Obstacles {
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Obstacles {
    pub fn add(&mut self, corners: [Vec3; 3]) {
        let base = self.positions.len() as u32;
        self.positions.extend(corners);
        self.triangles.push([base, base + 1, base + 2]);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.triangles.len()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loose {
    pub style: Style,
    pub budget: Budget,
    pub pins: Vec<VertexKey>,
    pub obstacles: Obstacles,
}

impl Loose {
    #[must_use]
    pub fn new(budget: Budget) -> Loose {
        Loose {
            style: Style::loose(),
            budget,
            pins: Vec::new(),
            obstacles: Obstacles::default(),
        }
    }

    #[must_use]
    pub fn pinned(self, pins: Vec<VertexKey>) -> Loose {
        Loose { pins, ..self }
    }

    #[must_use]
    pub fn obstacles(self, obstacles: Obstacles) -> Loose {
        Loose { obstacles, ..self }
    }
}

impl ClothAsset {
    pub fn loose(model: &Model, loose: &Loose) -> Result<ClothAsset> {
        let anatomy = Anatomy::recognize(model);
        let figure = Figure::new(model, &anatomy)?;
        let drawn = figure.drawn();
        let mut roles: Vec<Role> = drawn
            .iter()
            .map(|drawn| match drawn {
                true => Role::Free,
                false => Role::Skinned,
            })
            .collect();
        for index in loose.pins.iter().filter_map(|key| figure.index(*key)) {
            if drawn[index as usize] {
                roles[index as usize] = Role::Pinned;
            }
        }
        let members: Vec<u32> = (0..drawn.len() as u32)
            .filter(|vertex| drawn[*vertex as usize])
            .collect();
        let first = members.first().copied().ok_or(Error::Bare)?;
        let shell = Shell::new(&[], &[]);
        let mut sheet = Sheet::new(&figure, &members, &roles).ok_or(Error::Bare)?;
        let budget = loose.budget.sanitized();
        let mut spacing = budget.spacing;
        for _ in 0..ROUNDS {
            sheet.reduce(spacing, &shell);
            if sheet.count() <= budget.piece_particles as usize {
                break;
            }
            spacing *= GROWTH;
        }
        let spreads = vec![1.0; drawn.len()];
        let proxy = sheet.proxy(&figure, &spreads).ok_or(Error::Bare)?;
        let root = model.roots.first().copied().unwrap_or(NodeId(0));
        let context = ConstraintContext {
            figure: &figure,
            body: &shell,
            body_normals: &[],
            body_triangles: &[],
            root,
            pins_loose_parts: !loose.pins.is_empty(),
        };
        let blank = Piece {
            key: PieceKey::from(figure.key(first)),
            name: NAME.to_owned(),
            kind: PieceKind::Sheet,
            preset: Preset::Cape,
            style: loose.style.clone(),
            layer: 0,
            outside: Vec::new(),
            particles: Vec::new(),
            edges: Vec::new(),
            bends: Vec::new(),
            tethers: Vec::new(),
            triangles: Vec::new(),
            strand_nodes: Vec::new(),
            bindings: Vec::new(),
        };
        let mut piece =
            build_constraints(&context, proxy, &loose.style, blank).ok_or(Error::Bare)?;
        for binding in &mut piece.bindings {
            binding.blend = 1.0;
        }
        let body = obstacle_body(&loose.obstacles, root, &model.bounds());
        let mut pieces = vec![piece];
        clear(&mut pieces, &body);
        Ok(ClothAsset {
            limbs: vec![None; figure.rest_worlds.len()],
            rest_worlds: figure.rest_worlds,
            pieces,
            body,
        })
    }
}

fn obstacle_body(obstacles: &Obstacles, root: NodeId, cloth: &Bounds) -> Body {
    let reach = Reach {
        bounds: *cloth,
        margin: cloth.longest(),
    };
    let mut weights = [0.0; INFLUENCES];
    weights[0] = 1.0;
    let mut body = Body::default();
    let mut corners = Vec::new();
    for triangle in &obstacles.triangles {
        let Some(at) = triangle
            .iter()
            .map(|corner| obstacles.positions.get(*corner as usize).copied())
            .collect::<Option<Vec<Vec3>>>()
        else {
            continue;
        };
        let at = [at[0], at[1], at[2]];
        if !at.iter().all(|corner| corner.is_finite()) || !is_proper(at) {
            continue;
        }
        corners.clear();
        split(at, &reach, &mut corners);
        for piece in &corners {
            let base = body.vertices.len() as u32;
            body.vertices.extend(piece.iter().map(|rest| BodyVertex {
                rest: *rest,
                joints: [root; INFLUENCES],
                weights,
            }));
            body.worn.push([base, base + 1, base + 2]);
        }
    }
    body
}

struct Reach {
    bounds: Bounds,
    margin: f32,
}

fn split(corners: [Vec3; 3], reach: &Reach, out: &mut Vec<[Vec3; 3]>) {
    if !Bounds::from_points(corners).overlaps(&reach.bounds, reach.margin) {
        return;
    }
    let lengths = [0, 1, 2].map(|side| corners[side].distance(corners[(side + 1) % 3]));
    let (side, longest) =
        lengths
            .iter()
            .copied()
            .enumerate()
            .fold((0, 0.0f32), |best, (side, length)| match length > best.1 {
                true => (side, length),
                false => best,
            });
    if longest <= LONGEST_OBSTACLE_EDGE {
        out.push(corners);
        return;
    }
    let [a, b, c] = [
        corners[side],
        corners[(side + 1) % 3],
        corners[(side + 2) % 3],
    ];
    let middle = (a + b) * 0.5;
    split([a, middle, c], reach, out);
    split([middle, b, c], reach, out);
}
