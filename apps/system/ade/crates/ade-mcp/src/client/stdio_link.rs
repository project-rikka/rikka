use std::process::Stdio;

use rikka_mcp::protocol::Message;
use rikka_mcp::{Arrivals, Link, Sending, StreamLink};
use tokio::process::{Child, ChildStderr, Command};

#[derive(Debug)]
pub(crate) struct StdioLink {
    stream: StreamLink,
    _child: Child,
}

impl StdioLink {
    pub(crate) fn spawn(
        mut command: Command,
    ) -> std::io::Result<(StdioLink, Arrivals, Option<ChildStderr>)> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("the process has no input"))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("the process has no output"))?;
        let stderr = child.stderr.take();

        let (stream, arrivals) = StreamLink::new(output, input);
        let link = StdioLink {
            stream,
            _child: child,
        };
        Ok((link, arrivals, stderr))
    }
}

impl Link for StdioLink {
    fn send<'a>(&'a self, message: &'a Message) -> Sending<'a> {
        self.stream.send(message)
    }
}
