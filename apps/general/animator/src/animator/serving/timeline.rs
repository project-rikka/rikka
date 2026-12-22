use animator_assistant::TimelineRequest;
use rikka_tool::Reply;
use serde_json::json;

use super::ToolResult;
use crate::animator::Animator;

impl Animator {
    pub(super) fn move_timeline(&mut self, request: &TimelineRequest) -> ToolResult {
        let subject = request
            .subject
            .as_deref()
            .map(|name| self.subject_called(name))
            .transpose()?;
        if let Some(subject) = subject {
            self.choose_subject(subject);
        }
        if let Some(frame) = request.frame {
            if self.transport.is_playing() {
                self.transport.pause();
            }
            self.go_to(frame);
        }
        if let Some(play) = request.play
            && play != self.transport.is_playing()
        {
            self.play_pause();
        }
        Ok(Reply::json(&json!({
            "frame": self.transport.frame(),
            "lastFrame": self.transport.last_frame(),
            "playing": self.transport.is_playing(),
            "subject": self.subject.and_then(|subject| self.subject_named(subject)),
        })))
    }
}
