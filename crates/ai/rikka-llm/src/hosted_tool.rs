#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostedTool {
    WebSearch,
    WebFetch,
    CodeExecution,
    BashCodeExecution,
    TextEditorCodeExecution,
}

impl HostedTool {
    const ALL: [HostedTool; 5] = [
        HostedTool::WebSearch,
        HostedTool::WebFetch,
        HostedTool::CodeExecution,
        HostedTool::BashCodeExecution,
        HostedTool::TextEditorCodeExecution,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            HostedTool::WebSearch => "web_search",
            HostedTool::WebFetch => "web_fetch",
            HostedTool::CodeExecution => "code_execution",
            HostedTool::BashCodeExecution => "bash_code_execution",
            HostedTool::TextEditorCodeExecution => "text_editor_code_execution",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            HostedTool::WebSearch => "WebSearch",
            HostedTool::WebFetch => "WebFetch",
            HostedTool::CodeExecution
            | HostedTool::BashCodeExecution
            | HostedTool::TextEditorCodeExecution => "CodeExecution",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<HostedTool> {
        HostedTool::ALL.into_iter().find(|tool| tool.name() == name)
    }
}
