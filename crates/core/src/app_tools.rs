//! The app's own tools, which every assistant gets: they show something beside the chat, use the
//! browser there and propose feedback for the makers of the app.

use std::sync::LazyLock;

use serde_json::{Value, json};

use crate::browser_tools::BrowserRequest;
use crate::feedback::FeedbackInput;
use crate::model::Activity;
use crate::view_tools::ViewRequest;

/// Names, descriptions and input schemas, as MCP lists them.
static TOOLS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    [
        include_str!("../prompts/app_tools.json"),
        include_str!("../prompts/browser_tools.json"),
    ]
    .into_iter()
    .flat_map(|text| {
        serde_json::from_str::<Vec<Value>>(text).expect("the tools in `prompts` are valid JSON")
    })
    .collect()
});

pub fn list() -> Value {
    json!({"tools": *TOOLS})
}

/// The tools that run without the assistant's review: all but the ones that act on a page.
pub fn unreviewed() -> Vec<String> {
    TOOLS
        .iter()
        .filter(|tool| tool["annotations"]["destructiveHint"] != true)
        .filter_map(|tool| tool["name"].as_str().map(String::from))
        .collect()
}

/// A call to one of the tools, checked.
#[derive(Debug)]
pub enum AppTool {
    View(ViewRequest),
    Feedback(FeedbackInput),
    Browser(BrowserRequest),
}

impl AppTool {
    pub fn read(name: &str, arguments: &Value) -> Result<Self, String> {
        if let Some(view) = ViewRequest::read(name, arguments) {
            return view.map(Self::View);
        }
        if let Some(input) = FeedbackInput::read(name, arguments) {
            return input.map(Self::Feedback);
        }
        match BrowserRequest::read(name, arguments) {
            Some(request) => request.map(Self::Browser),
            None => Err(format!("Unknown tool {name}")),
        }
    }
}

/// How the chat shows a call, also one that never ran.
pub fn activity(name: &str, arguments: &Value) -> Activity {
    let text = |field: &str| arguments[field].as_str().map(String::from);
    match name {
        // Which of the actions on a page it is.
        "preview_act" => Activity::Browser {
            tool: text("action").unwrap_or_default(),
            detail: text("text").or_else(|| text("key")),
        },
        _ => Activity::Browser {
            tool: name.trim_start_matches("preview_").to_string(),
            detail: text("url").or_else(|| text("text")),
        },
    }
}
