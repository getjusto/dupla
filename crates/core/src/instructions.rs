//! What every assistant is told besides the person's messages, and the guides it can read. As in
//! T3 Code, each subject is a section of its own: every assistant's program takes them its way.

use std::fmt::Write as _;
use std::path::Path;

use crate::error::Result;
use crate::files::{self, ChatDir};
use crate::mcp::ReadyMcpServer;
use crate::model::Workspace;
use crate::programs::ProjectProgram;
use crate::store::ProjectRecord;

const ASSISTANT: &str = include_str!("../prompts/assistant.md");
/// What the assistant can use of the computer, in the place of `{computer}`.
const COMPUTER: &str = if cfg!(windows) {
    include_str!("../prompts/computer_windows.md")
} else {
    include_str!("../prompts/computer_mac.md")
};
/// What a program of a project says when it can't start in the sandbox of Codex, in the place of
/// `{refusal}`.
const REFUSAL: &str = if cfg!(windows) {
    ""
} else {
    " (`sandbox_apply: Operation not permitted`)"
};
const BROWSER: &str = include_str!("../prompts/browser.md");
const PROGRAM: &str = include_str!("../prompts/program.md");
const RUNTIME: &str = include_str!("../prompts/runtime.md");

/// Named sections, in the order the assistant reads them.
#[derive(Debug, Clone)]
pub struct Instructions(Vec<(&'static str, String)>);

impl Instructions {
    pub fn sections(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.0.iter().map(|(name, text)| (*name, text.as_str()))
    }

    /// Everything as one text, for a program that takes a single one.
    pub fn text(&self) -> String {
        let sections: Vec<&str> = self.sections().map(|(_, text)| text).collect();
        sections.join("\n\n")
    }
}

/// The program that runs the assistant and what the person chose for it.
#[derive(Debug, Clone, Copy)]
pub struct Runtime<'a> {
    pub harness: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
}

/// Writes the guides of the project and answers the instructions that point to them.
pub fn prepare(
    workspace: &Workspace,
    project: Option<&ProjectRecord>,
    program: Option<&ProjectProgram>,
    mcp_servers: &[ReadyMcpServer],
    chat_dir: &ChatDir,
    runtime: Runtime<'_>,
) -> Result<Instructions> {
    let mut sections = vec![
        (
            "assistant",
            ASSISTANT.trim().replace("{computer}", COMPUTER.trim()),
        ),
        ("browser", BROWSER.trim().to_string()),
        ("runtime", runtime.text()),
        ("workspace", describe(workspace)),
    ];
    let guides = project.map_or(&[][..], |project| &project.file.guides);
    files::write_guides(&chat_dir.guides(), guides)?;
    if let (Some(project), Some(program)) = (project, program) {
        sections.push(("program", describe_program(project, program)));
    } else if let Some(project) = project
        && !project.file.instructions.trim().is_empty()
    {
        let text = project.file.instructions.trim();
        sections.push((
            "project",
            format!("<project_instructions>\n{text}\n</project_instructions>"),
        ));
    }
    if !mcp_servers.is_empty() {
        sections.push(("mcp", describe_mcp(mcp_servers)));
    }
    if !guides.is_empty() {
        let mut list = String::new();
        for guide in guides {
            let path = chat_dir.guides().join(format!("{}.md", guide.id));
            let _ = writeln!(list, "- {}: {}", path.display(), guide.description);
        }
        sections.push(("guides", format!("<guides>\n{list}</guides>")));
    }
    let notes = files::instructions(Path::new(&workspace.folder))?.text;
    if !notes.trim().is_empty() {
        let notes = notes.trim();
        sections.push((
            "notes",
            format!("<notes_from_the_person>\n{notes}\n</notes_from_the_person>"),
        ));
    }
    Ok(Instructions(sections))
}

impl Runtime<'_> {
    fn text(self) -> String {
        let model = match (self.model, self.effort) {
            (Some(model), Some(effort)) => format!(", as {model} with {effort} reasoning effort"),
            (Some(model), None) => format!(", as {model}"),
            _ => String::new(),
        };
        RUNTIME
            .trim()
            .replace("{harness}", self.harness)
            .replace("{model}", &model)
    }
}

fn describe(workspace: &Workspace) -> String {
    let mut text = format!("<workspace>\nName: {}\n", workspace.name);
    if let Some(project) = &workspace.project {
        let _ = writeln!(text, "Platform: {}", project.provider);
        if project.command.is_some() && !project.is_connected {
            text.push_str("Not connected: the person has to connect it in the app.\n");
        }
    }
    if let Some(admin) = &workspace.admin_url {
        let _ = writeln!(text, "Admin: {admin}");
    }
    if let Some(site) = &workspace.site_url {
        let _ = writeln!(text, "Site: {site}");
    }
    text.push_str("</workspace>");
    text
}

fn describe_mcp(servers: &[ReadyMcpServer]) -> String {
    let mut text =
        String::from("<mcp_servers>\nConnected remote MCP servers available for this workspace:\n");
    for server in servers {
        let _ = writeln!(text, "- {} (server: `{}`)", server.name, server.id);
    }
    text.push_str("</mcp_servers>");
    text
}

/// How to use the program of the project: what the app knows of it and what its platform says.
fn describe_program(project: &ProjectRecord, program: &ProjectProgram) -> String {
    let unreviewed: String = program
        .unreviewed
        .iter()
        .map(|rule| format!("- `{} {}`\n", program.command, rule.join(" ")))
        .collect();
    PROGRAM
        .trim()
        .replace("{refusal}", REFUSAL)
        .replace("{command}", &program.command)
        .replace("{provider}", &project.file.provider.name)
        .replace("{unreviewed}", unreviewed.trim_end())
        // Last: the platform's own text stays as it is.
        .replace("{instructions}", project.file.instructions.trim())
}
