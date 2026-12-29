//! Dupla without its window. [`app::Dupla`] is the entry point; [`core::Host`] is what
//! the window provides.

mod agents;
pub mod app;
mod app_tools;
mod attachments;
mod backups;
pub mod browser;
mod browser_tools;
pub mod core;
pub mod dev;
mod documents;
mod enclosure;
pub mod error;
pub mod files;
mod gateway;
mod http;
pub mod identity;
mod instructions;
pub mod links;
mod markdown;
pub mod mcp;
pub mod model;
mod pictures;
mod programs;
pub mod project_file;
mod projects;
mod results;
mod search;
mod store;
mod system;
mod terminal;
mod text;
mod turns;
mod versions;
mod view_tools;

pub use system::{NewPicture, PictureFormat, make_picture};
