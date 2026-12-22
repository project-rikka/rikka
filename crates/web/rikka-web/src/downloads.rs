use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use rikka_engine_protocol::messages::command_download::Command;
use rikka_engine_protocol::messages::{
    CommandDownload, DownloadChanged, download_changed, to_engine,
};

use crate::runtime::Runtime;
use crate::session::Session;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DownloadState {
    Running,
    Paused,
    Finished,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub id: String,
    pub session: Option<Session>,
    pub state: DownloadState,
    pub uri: String,
    pub path: Option<PathBuf>,
    pub mime_type: String,
    pub received: u64,
    pub total: Option<u64>,
    pub can_resume: bool,
    pub dangerous: bool,
    pub private: bool,
}

impl Download {
    pub(crate) fn new(changed: DownloadChanged, session: Option<Session>) -> Download {
        Download {
            state: match changed.state() {
                download_changed::State::Unspecified | download_changed::State::Running => {
                    DownloadState::Running
                }
                download_changed::State::Paused => DownloadState::Paused,
                download_changed::State::Finished => DownloadState::Finished,
                download_changed::State::Cancelled => DownloadState::Cancelled,
                download_changed::State::Failed => DownloadState::Failed,
            },
            id: changed.download,
            session,
            uri: changed.url,
            path: (!changed.path.is_empty())
                .then(|| PathBuf::from(std::ffi::OsString::from_vec(changed.path))),
            mime_type: changed.mime_type,
            received: changed.received,
            total: (changed.total > 0).then_some(changed.total),
            can_resume: changed.can_resume,
            dangerous: changed.dangerous,
            private: changed.incognito,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DownloadCommand {
    Pause,
    Resume,
    Cancel,
    Remove,
    Keep,
}

impl Runtime {
    pub fn command_download(&self, id: impl Into<String>, command: DownloadCommand) {
        let command = match command {
            DownloadCommand::Pause => Command::Pause,
            DownloadCommand::Resume => Command::Resume,
            DownloadCommand::Cancel => Command::Cancel,
            DownloadCommand::Remove => Command::Remove,
            DownloadCommand::Keep => Command::Keep,
        };
        self.send(to_engine::Message::CommandDownload(CommandDownload {
            download: id.into(),
            command: command.into(),
        }));
    }
}
