use std::path::Path;
use std::time::Duration;

use super::{DecodedFrame, FrameReader};
use crate::read::VideoInfo;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameState<T> {
    Exact(T),
    Near(T),
    Waiting,
    Offline,
}

impl<T> FrameState<T> {
    pub fn shown(&self) -> Option<&T> {
        match self {
            Self::Exact(shown) | Self::Near(shown) => Some(shown),
            Self::Waiting | Self::Offline => None,
        }
    }

    pub fn is_exact(&self) -> bool {
        matches!(self, Self::Exact(_))
    }

    pub fn is_final(&self) -> bool {
        matches!(self, Self::Exact(_) | Self::Offline)
    }
}

pub struct Footage<T: Clone + Send + 'static> {
    reader: Result<FrameReader<T>, String>,
    fit: Option<Option<(u32, u32)>>,
    last: Option<T>,
}

impl<T: Clone + Send + 'static> Footage<T> {
    pub fn open(
        path: impl AsRef<Path>,
        convert: impl FnMut(DecodedFrame<'_>) -> Option<T> + Send + 'static,
    ) -> Self {
        let path = path.as_ref();
        let reader = FrameReader::open(path, convert).map_err(|error| {
            tracing::warn!("failed to open {}: {error}", path.display());
            error.to_string()
        });
        Self {
            reader,
            fit: None,
            last: None,
        }
    }

    pub fn on_ready(&self, wake: impl Fn() + Send + Sync + 'static) {
        if let Ok(reader) = &self.reader {
            reader.on_ready(wake);
        }
    }

    pub fn info(&self) -> Option<VideoInfo> {
        self.reader.as_ref().ok().and_then(FrameReader::info)
    }

    pub fn failure(&self) -> Option<String> {
        match &self.reader {
            Ok(reader) => reader.failure(),
            Err(failure) => Some(failure.clone()),
        }
    }

    pub fn is_offline(&self) -> bool {
        match &self.reader {
            Ok(reader) => reader.failure().is_some(),
            Err(_) => true,
        }
    }

    pub fn fit(&mut self, within: Option<(u32, u32)>) {
        let Ok(reader) = &self.reader else {
            return;
        };
        if self.fit != Some(within) {
            reader.fit(within);
            self.fit = Some(within);
        }
    }

    pub fn keep(&self, behind: usize, beyond: usize) {
        if let Ok(reader) = &self.reader {
            reader.keep(behind, beyond);
        }
    }

    pub fn want(&self, at: Duration, ahead: Duration) {
        if let Ok(reader) = &self.reader {
            reader.want(at, ahead);
        }
    }

    pub fn frame(&mut self, at: Duration) -> FrameState<T> {
        if self.is_offline() {
            return FrameState::Offline;
        }
        let found = self
            .reader
            .as_ref()
            .ok()
            .and_then(|reader| reader.frame(at));
        match (found, &self.last) {
            (Some((_, value)), _) => {
                self.last = Some(value.clone());
                FrameState::Exact(value)
            }
            (None, Some(last)) => FrameState::Near(last.clone()),
            (None, None) => FrameState::Waiting,
        }
    }
}

impl<T: Clone + Send + 'static> std::fmt::Debug for Footage<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Footage")
            .field("reader", &self.reader)
            .field("fit", &self.fit)
            .field("shown", &self.last.is_some())
            .finish()
    }
}
