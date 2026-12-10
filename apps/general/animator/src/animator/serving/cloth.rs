use animator_inspector::ClothEditing;
use std::sync::Arc;

use animator_assistant::PieceRequest;
use animator_cast::{FigureId, Garment};
use animator_cloth::{FigurePhysics, Knob, PhysicsMode, kind_id, preset_id};
use rikka_physics_bones::RigSource;
use rikka_physics_tailor::{AnalyzedPiece, ClothAnalysis, ClothTuning, Quality};
use rikka_tool::Reply;
use serde_json::{Map, Value as Json, json};

use super::{ServeError, ToolResult, round};
use crate::animator::Animator;

impl Animator {
    fn analyzed_cloth(
        &mut self,
        id: FigureId,
        figure: &str,
    ) -> Result<Arc<ClothAnalysis>, ServeError> {
        self.analyze_now(id)
            .ok_or_else(|| ServeError::FigureRemoved {
                name: figure.to_owned(),
            })?
            .map_err(ServeError::Cloth)
    }

    pub(super) fn read_cloth(&mut self, figure: &str) -> ToolResult {
        let id = self.figure_called(figure)?;
        let analysis = self.analyzed_cloth(id, figure)?;
        let Some(cast_figure) = self.cast.figure(id) else {
            return Err(ServeError::FigureRemoved {
                name: figure.to_owned(),
            });
        };
        let cloth_settings = cast_figure.cloth.cloth_settings();
        let pieces: Vec<Json> = analysis
            .pieces()
            .iter()
            .map(|piece| {
                let garment = Garment::new(cloth_settings, piece);
                let tuning = described(&garment.tuning);
                json!({
                    "piece": piece.name,
                    "kind": kind_id(piece.kind),
                    "preset": preset_id(garment.preset),
                    "suggested": preset_id(piece.suggested_preset),
                    "enabled": garment.enabled,
                    "layer": garment.layer.map_or_else(|| json!("auto"), |layer| json!(layer + 1)),
                    "feel": tuning,
                    "detailed": garment.detailed,
                })
            })
            .collect();
        let quality = match self.cloth_quality() {
            Quality::Low => "low",
            Quality::Medium => "medium",
            Quality::High => "high",
        };
        let counts = cast_figure.rig.counts();
        let source = match cast_figure.rig.source() {
            RigSource::Empty => "none",
            RigSource::PmxBodies => "pmx_bodies",
            RigSource::VrmSprings => "vrm_springs",
            RigSource::Swings => "swings",
        };
        Ok(Reply::json(&json!({
            "figure": figure,
            "physics": cast_figure.physics.mode.id(),
            "bones": {
                "source": source,
                "bodies": counts.bodies,
                "joints": counts.joints,
                "chains": counts.chains,
                "bones": counts.bones,
                "gravity": round(cast_figure.physics.gravity),
            },
            "quality": quality,
            "feel": described(&cloth_settings.tuning()),
            "pieces": pieces,
        })))
    }

    pub(super) fn set_cloth(
        &mut self,
        figure: &str,
        physics: Option<PhysicsMode>,
        gravity: Option<f32>,
        whole: &[(Knob, f32)],
        orders: &[PieceRequest],
    ) -> ToolResult {
        let id = self.figure_called(figure)?;
        let restyles = !whole.is_empty() || !orders.is_empty();
        let chosen = match restyles {
            true => self.chosen_pieces(id, figure, orders)?,
            false => Vec::new(),
        };
        self.edit_figure_physics(id, |current| {
            let current = FigurePhysics {
                mode: physics.unwrap_or(current.mode),
                ..current
            };
            current.with_gravity(gravity.unwrap_or(current.gravity))
        });
        if restyles {
            self.restyle(id, whole, chosen);
        }
        self.read_cloth(figure)
    }

    fn chosen_pieces(
        &mut self,
        id: FigureId,
        figure: &str,
        orders: &[PieceRequest],
    ) -> Result<Vec<(AnalyzedPiece, PieceRequest)>, ServeError> {
        let analysis = self.analyzed_cloth(id, figure)?;
        orders
            .iter()
            .map(|request| {
                analysis
                    .pieces()
                    .iter()
                    .find(|piece| piece.name == request.piece)
                    .cloned()
                    .map(|piece| (piece, request.clone()))
                    .ok_or_else(|| unknown(figure, &request.piece, analysis.pieces()))
            })
            .collect()
    }

    fn restyle(
        &mut self,
        id: FigureId,
        whole: &[(Knob, f32)],
        chosen: Vec<(AnalyzedPiece, PieceRequest)>,
    ) {
        let Some(figure) = self.cast.figure(id) else {
            return;
        };
        let mut cloth_settings = (**figure.cloth.cloth_settings()).clone();
        let mut tuning = cloth_settings.tuning();
        for (knob, value) in whole {
            knob.set(&mut tuning, *value);
        }
        cloth_settings.set_tuning(tuning);
        for (piece, request) in chosen {
            let settings = cloth_settings.settings_mut(&piece);
            if request.reset {
                settings.tuning = ClothTuning::NEUTRAL;
                settings.style = None;
            }
            if let Some(preset) = request.preset {
                settings.preset = Some(preset);
                settings.style = None;
            }
            if let Some(enabled) = request.enabled {
                settings.enabled = enabled;
            }
            for (knob, value) in request.feel {
                knob.set(&mut settings.tuning, value);
                settings.style = None;
            }
        }
        self.apply_cloth_settings(id, Arc::new(cloth_settings));
    }
}

fn described(tuning: &ClothTuning) -> Map<String, Json> {
    Knob::ALL
        .into_iter()
        .map(|knob| (knob.id().to_owned(), round(knob.get(tuning))))
        .collect()
}

fn unknown(figure: &str, piece: &str, pieces: &[AnalyzedPiece]) -> ServeError {
    match pieces.is_empty() {
        true => ServeError::NoPieces {
            figure: figure.to_owned(),
        },
        false => ServeError::UnknownPiece {
            figure: figure.to_owned(),
            piece: piece.to_owned(),
            pieces: pieces
                .iter()
                .map(|piece| format!("\"{}\"", piece.name))
                .collect::<Vec<String>>()
                .join(", "),
        },
    }
}
