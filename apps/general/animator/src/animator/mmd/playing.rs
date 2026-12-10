use animator_cast::{Span, time_of};
use animator_mmd_layout::PlayWork;

use crate::animator::Animator;

impl PlayWork for Animator {
    fn play_pause(&mut self) {
        Animator::play_pause(self);
    }

    fn toggle_repeat(&mut self) {
        Animator::toggle_repeat(self);
    }

    fn play_span(&self) -> (Option<u32>, Option<u32>) {
        let span = self.transport.span();
        let frame = |time: f32| animator_cast::frame_of(time);
        (span.start.map(frame), span.stop.map(frame))
    }

    fn set_play_start(&mut self, frame: Option<u32>) {
        let span = self.transport.span();
        self.transport.set_span(Span {
            start: frame.map(time_of),
            ..span
        });
    }

    fn set_play_stop(&mut self, frame: Option<u32>) {
        let span = self.transport.span();
        self.transport.set_span(Span {
            stop: frame.map(time_of),
            ..span
        });
    }

    fn set_volume(&mut self, volume: f32) {
        self.set_monitor_volume(volume);
    }
}
