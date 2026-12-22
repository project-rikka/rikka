mod camera;
mod change;
mod cloth;
mod error;
mod exporting;
mod figure;
mod file;
mod history;
mod importing;
mod inspect;
mod items;
mod keys;
mod library;
mod liquids;
mod look;
mod naming;
mod pose;
mod render;
mod scene;
mod screens;
mod sound;
mod timeline;
mod wearing;
mod wind;

use animator_assistant::{ToolRequest, number};
use rikka_model::glam::Vec3;
use rikka_tool::Reply;
use serde_json::{Value as Json, json};

pub(crate) use error::ServeError;
pub(super) use history::Seen;
pub(super) use importing::Importing;

use crate::animator::Animator;

pub(crate) type ToolResult = Result<Reply, ServeError>;
pub(crate) type Answer = rikka_assist::Answer<ServeError>;
type Outcome = Result<Json, ServeError>;

const MOST_FRAMES: usize = 12;

impl Animator {
    pub(crate) fn serve(&mut self, request: ToolRequest, answer: Answer) {
        let answer = self.catching_up(answer);
        let result = match request {
            ToolRequest::Scene => Ok(self.describe_scene()),
            ToolRequest::Inspect(request) => self.inspect(&request),
            ToolRequest::Look(query) => self.read_look(&query),
            ToolRequest::Nodes(query) => self.read_nodes(&query),
            ToolRequest::Library(query) => Ok(self.search_library(&query)),
            ToolRequest::Timeline(request) => self.move_timeline(&request),
            ToolRequest::History(request) => self.travel(request),
            ToolRequest::RemoveFigure { figure } => self.remove_figure(&figure),
            ToolRequest::New { discard } => self.start_new(discard),
            ToolRequest::Render(request) => return self.render(request, None, answer),
            ToolRequest::Edit(request) => return self.change(request, answer),
            ToolRequest::Import(files) => return self.import(files, answer),
            ToolRequest::Open { path, discard } => {
                return self.open_scene_by_tool(path, discard, answer);
            }
            ToolRequest::Save { path } => return self.save_scene_for_tool(path, answer),
            ToolRequest::Export(request) => return self.export_for_tool(request, answer),
        };
        self.finish(answer, result);
    }

    fn catching_up(&mut self, answer: Answer) -> Answer {
        let answer = answer.telling(self.news());
        self.note_seen();
        answer
    }

    pub(super) fn finish(&mut self, answer: Answer, result: ToolResult) {
        self.note_seen();
        answer.send(result);
    }

    fn frame_or_now(&self, frame: Option<u32>) -> u32 {
        frame.unwrap_or_else(|| self.transport.frame())
    }
}

fn frames_json(frames: impl IntoIterator<Item = u32>) -> Json {
    let frames: Vec<u32> = frames.into_iter().collect();
    match frames.as_slice() {
        [first, .., last] if frames.len() > MOST_FRAMES => {
            json!({ "keys": frames.len(), "first": first, "last": last })
        }
        _ => json!(frames),
    }
}

fn round(value: f32) -> Json {
    number(value).parse().map_or(Json::Null, Json::Number)
}

fn rounded(point: Vec3) -> Json {
    Json::Array(point.to_array().into_iter().map(round).collect())
}
