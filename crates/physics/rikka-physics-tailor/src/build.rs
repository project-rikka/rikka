use glam::Vec3;
use rikka_humanoid::Anatomy;
use rikka_model_core::{Model, NodeId};

use crate::PARALLEL;
use crate::analysis::{AnalyzedPiece, ClothAnalysis, MeshFeatures};
use crate::asset::{Body, ClothAsset, Piece, PieceKind};
use crate::body::{colliders, skin_of, worn_body};
use crate::budget::Budget;
use crate::cloth_settings::{ClothSettings, Role};
use crate::constraints::{ConstraintContext, build_constraints};
use crate::error::Result;
use crate::figure::Figure;
use crate::geometry::{Feature, TriangleTree, doubled_area_normal};
use crate::layers::layer;
use crate::outside::{limbs, outside};
use crate::proxy::Proxy;
use crate::separate::separate;
use crate::sheet::Sheet;
use crate::strands::{BandWidths, strands};
use crate::support::supports;

const GROWTH: f32 = 1.2;
const ROUNDS: usize = 16;
const SETTLED_REACH: f32 = 0.02;
const FAR: f32 = 1.0;

pub(crate) fn clear(pieces: &mut [Piece], body: &Body) {
    let tree = TriangleTree::new(
        body.surfaces()
            .map(|corners| corners.map(|corner| body.vertices[corner as usize].rest))
            .collect(),
    );
    for particle in pieces.iter_mut().flat_map(|piece| &mut piece.particles) {
        particle.clearance = match tree.nearest(particle.rest, FAR) {
            Some(hit) => {
                let away = particle.rest - hit.closest.point;
                let behind = matches!(hit.closest.feature, Feature::Face)
                    && away.dot(doubled_area_normal(tree.corners(hit.triangle))) < 0.0;
                if behind { -hit.distance } else { hit.distance }
            }
            None => FAR,
        };
    }
}

impl ClothAsset {
    pub fn build(
        model: &Model,
        anatomy: &Anatomy,
        cloth_settings: &ClothSettings,
        budget: Budget,
    ) -> Result<ClothAsset> {
        let figure = Figure::new(model, anatomy)?;
        let mut features = MeshFeatures::new(&figure);
        let analysis = ClothAnalysis::from_features(&mut features, cloth_settings);
        Ok(ClothAsset::assemble(model, &figure, &analysis, budget))
    }

    pub fn from_analysis(
        model: &Model,
        anatomy: &Anatomy,
        analysis: &ClothAnalysis,
        budget: Budget,
    ) -> Result<ClothAsset> {
        let figure = Figure::new(model, anatomy)?;
        Ok(ClothAsset::assemble(model, &figure, analysis, budget))
    }

    fn assemble(
        model: &Model,
        figure: &Figure<'_>,
        analysis: &ClothAnalysis,
        budget: Budget,
    ) -> ClothAsset {
        let budget = budget.sanitized();
        let head = analysis.head();
        let mut roles = analysis.roles().to_vec();
        for piece in analysis.pieces().iter().filter(|piece| !piece.enabled) {
            for vertex in &piece.vertices {
                roles[*vertex as usize] = Role::Skinned;
            }
        }
        let skin = skin_of(analysis.skin_body(figure).clone());
        let spreads = analysis.spreads();
        let enabled: Vec<&AnalyzedPiece> = analysis
            .pieces()
            .iter()
            .filter(|piece| piece.enabled)
            .collect();
        let mut sheets: Vec<Option<Sheet>> = enabled
            .iter()
            .map(|piece| match piece.kind {
                PieceKind::Sheet => Sheet::new(figure, &piece.vertices, &roles),
                PieceKind::Strands => None,
            })
            .collect();
        let mut spacings = vec![budget.spacing; enabled.len()];
        let mut built: Vec<Option<f32>> = vec![None; enabled.len()];
        let mut ribbons: Vec<Option<Proxy>> = enabled.iter().map(|_| None).collect();
        for _ in 0..ROUNDS {
            for (at, piece) in enabled.iter().enumerate() {
                if built[at] == Some(spacings[at]) {
                    continue;
                }
                built[at] = Some(spacings[at]);
                match piece.kind {
                    PieceKind::Sheet => {
                        if let Some(sheet) = &mut sheets[at] {
                            sheet.reduce(spacings[at], &skin.shell);
                        }
                    }
                    PieceKind::Strands => {
                        ribbons[at] = strands(
                            figure,
                            head,
                            &piece.vertices,
                            &roles,
                            spreads,
                            BandWidths::from_band(spacings[at]),
                        );
                    }
                }
            }
            let counts: Vec<usize> = sheets
                .iter()
                .zip(&ribbons)
                .map(|(sheet, ribbon)| {
                    sheet.as_ref().map_or(0, Sheet::count) + ribbon.as_ref().map_or(0, Proxy::len)
                })
                .collect();
            let limit = budget.piece_limit(&counts);
            let crowded: Vec<usize> = (0..counts.len()).filter(|&at| counts[at] > limit).collect();
            if crowded.is_empty() {
                break;
            }
            for at in crowded {
                spacings[at] *= GROWTH;
            }
        }
        for (at, piece) in enabled.iter().enumerate() {
            if piece.kind == PieceKind::Strands && ribbons[at].is_none() {
                sheets[at] = Sheet::new(figure, &piece.vertices, &roles);
                if let Some(sheet) = &mut sheets[at] {
                    sheet.reduce(spacings[at], &skin.shell);
                }
            }
        }
        let context = ConstraintContext {
            figure,
            body: &skin.shell,
            body_normals: &skin.normals,
            body_triangles: &skin.body.triangles,
            root: model.roots.first().copied().unwrap_or(NodeId(0)),
            pins_loose_parts: true,
        };
        let mut pieces = Vec::new();
        let mut overrides = Vec::new();
        for ((piece, sheet), ribbon) in enabled.iter().zip(sheets).zip(ribbons) {
            let proxy = match ribbon {
                Some(ribbon) => Some(ribbon),
                None => sheet.and_then(|sheet| sheet.proxy(figure, spreads)),
            };
            let Some(proxy) = proxy else {
                continue;
            };
            let blank = Piece {
                key: piece.key,
                name: piece.name.clone(),
                kind: piece.kind,
                preset: piece.preset,
                style: piece.style.clone(),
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
            if let Some(constrained) = build_constraints(&context, proxy, &piece.style, blank) {
                pieces.push(constrained);
                overrides.push(piece.layer);
            }
        }
        layer(&mut pieces, &overrides);
        let held = PARALLEL.map(&pieces, supports);
        for (piece, held) in pieces.iter_mut().zip(held) {
            for (particle, support) in piece.particles.iter_mut().zip(held) {
                particle.support = support;
            }
        }
        let samples: Vec<(Vec3, f32)> = pieces
            .iter()
            .flat_map(|piece| piece.particles.iter())
            .filter(|particle| !particle.pinned && particle.reach >= SETTLED_REACH)
            .map(|particle| (particle.rest, particle.radius))
            .collect();
        let solid: Vec<bool> = roles
            .iter()
            .zip(analysis.details())
            .zip(figure.drawn())
            .map(|((role, detail), drawn)| {
                drawn
                    && match role {
                        Role::Body => true,
                        Role::Skinned => !detail,
                        Role::Free | Role::Pinned => false,
                    }
            })
            .collect();
        let mut body = skin.body;
        let worn = worn_body(figure, &solid, &roles);
        let base = body.vertices.len() as u32;
        body.vertices.extend(worn.vertices);
        body.worn = worn
            .triangles
            .into_iter()
            .map(|corners| corners.map(|corner| corner + base))
            .collect();
        separate(&mut body, &pieces);
        body.colliders = colliders(figure, &solid, &samples);
        clear(&mut pieces, &body);
        let limbs = limbs(figure.anatomy, figure.rest_worlds.len());
        outside(&mut pieces, &body, &limbs, &figure.rest_worlds);
        ClothAsset {
            rest_worlds: figure.rest_worlds.clone(),
            limbs,
            pieces,
            body,
        }
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.pieces.iter().map(|piece| piece.particles.len()).sum()
    }
}
