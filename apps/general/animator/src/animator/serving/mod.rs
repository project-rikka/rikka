mod camera;
mod cloth;
mod error;
mod figure;
mod file;
mod keys;
mod look;
mod pose;
mod render;
mod scene;
mod sound;
mod timeline;
mod wind;

use animator_assistant::{ToolRequest, number};
use rikka_model::glam::Vec3;
use rikka_tool::Reply;
use serde_json::Value as Json;
use tokio::sync::oneshot;

pub(crate) use error::ServeError;

use animator_cast::FigureId;

use crate::animator::Animator;

pub(crate) type ToolResult = Result<Reply, ServeError>;
pub(crate) type ReplySender = oneshot::Sender<ToolResult>;

impl Animator {
    pub(crate) fn handle_tool_request(&mut self, request: ToolRequest, reply: ReplySender) {
        self.in_undo_group(move |animator| {
            let result = match request {
                ToolRequest::Scene => Ok(animator.describe_scene()),
                ToolRequest::Figure { figure, frame } => animator.read_figure(&figure, frame),
                ToolRequest::Pose { figure, keys } => animator.pose_keys(&figure, keys),
                ToolRequest::Look(query) => animator.read_look(&query),
                ToolRequest::Nodes(query) => animator.read_nodes(&query),
                ToolRequest::EditGraph(edits) => animator.edit_graph(&edits),
                ToolRequest::Materials(edits) => animator.set_materials(&edits),
                ToolRequest::LookKeys(keys) => animator.key_look(&keys),
                ToolRequest::ResetLook(reset) => animator.reset_look_graphs(reset),
                ToolRequest::Camera { keys } => Ok(animator.key_camera(&keys)),
                ToolRequest::Keys(request) => animator.work_keys(&request),
                ToolRequest::Timeline { frame, play } => Ok(animator.move_timeline(frame, play)),
                ToolRequest::Cloth { figure } => animator.read_cloth(&figure),
                ToolRequest::SetCloth {
                    figure,
                    physics,
                    gravity,
                    feel,
                    pieces,
                } => animator.set_cloth(&figure, physics, gravity, &feel, &pieces),
                ToolRequest::Wind { frame } => Ok(animator.read_wind(frame)),
                ToolRequest::SetWind(edit) => Ok(animator.set_wind(&edit)),
                ToolRequest::Sound { frame } => Ok(animator.read_sound(frame)),
                ToolRequest::SetSound(edits) => return animator.set_sound(edits, reply),
                ToolRequest::Render(request) => return animator.render(request, reply),
                ToolRequest::SaveScene { path } => {
                    return animator.save_scene_for_tool(path, reply);
                }
                ToolRequest::OpenScene { path, discard } => {
                    return animator.open_scene_by_tool(path, discard, reply);
                }
                ToolRequest::ExportMotion(request) => {
                    return animator.export_motion_for_tool(request, reply);
                }
            };
            let _ = reply.send(result);
        });
    }

    fn handles(&self) -> Vec<(String, FigureId)> {
        let figures = self.cast.figures();
        figures
            .iter()
            .enumerate()
            .map(|(at, figure)| {
                let before = figures[..at]
                    .iter()
                    .filter(|earlier| earlier.name == figure.name)
                    .count();
                let handle = match before {
                    0 => figure.name.clone(),
                    more => format!("{} ({})", figure.name, more + 1),
                };
                (handle, figure.id)
            })
            .collect()
    }

    fn figure_called(&self, name: &str) -> Result<FigureId, ServeError> {
        let handles = self.handles();
        if let Some((_, id)) = handles.iter().find(|(handle, _)| handle == name) {
            return Ok(*id);
        }
        match handles.is_empty() {
            true => Err(ServeError::NoFigures),
            false => Err(ServeError::UnknownFigure {
                name: name.to_owned(),
                figures: handles
                    .iter()
                    .map(|(handle, _)| format!("\"{handle}\""))
                    .collect::<Vec<String>>()
                    .join(", "),
            }),
        }
    }

    fn frame_or_now(&self, frame: Option<u32>) -> u32 {
        frame.unwrap_or_else(|| self.transport.frame())
    }
}

pub(super) fn round(value: f32) -> Json {
    number(value).parse().map_or(Json::Null, Json::Number)
}

pub(super) fn rounded(point: Vec3) -> Json {
    Json::Array(point.to_array().into_iter().map(round).collect())
}
