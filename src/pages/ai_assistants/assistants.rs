use crate::syntax::CodeLanguage;

pub(super) const ADDRESS: &str = "{address}";
pub(super) const SERVER: &str = "{server}";
pub(super) const SIGN_IN: &str =
    "Sign in in the browser window that opens, check what it may do, and choose Allow access.";

pub(super) struct Example {
    pub title: &'static str,
    pub language: CodeLanguage,
    pub code: &'static str,
}

pub(super) struct Assistant {
    pub name: &'static str,
    pub anchor: &'static str,
    pub steps: &'static [&'static str],
    pub example: Option<Example>,
}

pub(super) const ASSISTANTS: [Assistant; 6] = [
    Assistant {
        name: "Claude",
        anchor: "claude",
        steps: &[
            "On claude.ai or in Claude Desktop, open Settings, then Connectors.",
            "Choose Add custom connector, name it, paste the MCP address and choose Add.",
            "Choose Connect next to it.",
            SIGN_IN,
        ],
        example: None,
    },
    Assistant {
        name: "ChatGPT",
        anchor: "chatgpt",
        steps: &[
            "On chatgpt.com, open Plugins, choose the plus button, then Add custom MCP server.",
            "Name it and paste the MCP address.",
            "Review the warning, choose I understand and want to continue, then Create as a plugin.",
            SIGN_IN,
        ],
        example: None,
    },
    Assistant {
        name: "Claude Code",
        anchor: "claude-code",
        steps: &[
            "Add the server with the command below.",
            "In Claude Code, run /mcp, pick the server and choose Authenticate.",
            SIGN_IN,
        ],
        example: Some(Example {
            title: "Terminal",
            language: CodeLanguage::Shell,
            code: "claude mcp add --transport http {server} {address}",
        }),
    },
    Assistant {
        name: "Codex",
        anchor: "codex",
        steps: &[
            "Add the server with the first command below.",
            "Sign in with the second one.",
            SIGN_IN,
            "Start a new Codex chat. One that was already open doesn't see the server.",
        ],
        example: Some(Example {
            title: "Terminal",
            language: CodeLanguage::Shell,
            code: "codex mcp add {server} --url {address}\ncodex mcp login {server}",
        }),
    },
    Assistant {
        name: "Cursor",
        anchor: "cursor",
        steps: &[
            "Open Cursor Settings, then Tools & MCP, and choose New MCP Server.",
            "Add the server to mcp.json as shown below and save it.",
            "Choose Connect next to the server.",
            SIGN_IN,
        ],
        example: Some(Example {
            title: "mcp.json",
            language: CodeLanguage::Json,
            code: "{\n  \"mcpServers\": {\n    \"{server}\": {\n      \"url\": \"{address}\"\n    }\n  }\n}",
        }),
    },
    Assistant {
        name: "VS Code",
        anchor: "vs-code",
        steps: &[
            "Run MCP: Add Server from the Command Palette and choose HTTP.",
            "Paste the MCP address and name the server, or add it to .vscode/mcp.json as shown below.",
            "Start the server and allow it to sign in when VS Code asks.",
            SIGN_IN,
        ],
        example: Some(Example {
            title: ".vscode/mcp.json",
            language: CodeLanguage::Json,
            code: "{\n  \"servers\": {\n    \"{server}\": {\n      \"type\": \"http\",\n      \"url\": \"{address}\"\n    }\n  }\n}",
        }),
    },
];

impl Example {
    pub(super) fn filled(&self, address: &str, server: &str) -> String {
        self.code.replace(ADDRESS, address).replace(SERVER, server)
    }
}
