//! What the pages download goes to the files of the workspace, where the person and the assistant
//! find it. First to a folder of the app: nobody sees half of it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dupla_core::app::Dupla;
use dupla_core::model::AppEvent;
use tauri::Manager as _;
use tauri::webview::DownloadEvent;
use uuid::Uuid;

use super::Tabs;
use crate::emit;

/// Of a tab at once. A page could go on without end by itself.
const MAX_PENDING: usize = 3;

/// A download that hasn't ended.
#[derive(Debug)]
pub struct Download {
    tab_id: String,
    chat_id: String,
    workspace_id: String,
    name: String,
    /// The file where it is being written.
    place: PathBuf,
}

impl Tabs {
    /// What a tab downloads. Answers whether it can.
    pub(super) fn download(&self, tab_id: &str, event: DownloadEvent<'_>) -> bool {
        match event {
            DownloadEvent::Requested { url, destination } => {
                let Some(download) = self.start_download(tab_id, url.as_str(), destination) else {
                    return false;
                };
                destination.clone_from(&download.place);
                self.state().downloads.insert(url.into(), download);
                true
            }
            DownloadEvent::Finished { url, success, .. } => {
                let download = self.state().downloads.remove(url.as_str());
                if let Some(download) = download {
                    self.end_download(download, success);
                }
                true
            }
            _ => false,
        }
    }

    /// Forgets what a tab that is closing was downloading.
    pub(super) fn forget_downloads(&self, tab_id: &str) {
        let is_of_tab = |_: &String, download: &mut Download| download.tab_id == tab_id;
        let cut: Vec<_> = self.state().downloads.extract_if(is_of_tab).collect();
        for (_, download) in cut {
            let _ = std::fs::remove_file(download.place);
        }
    }

    fn start_download(&self, tab_id: &str, url: &str, suggested: &Path) -> Option<Download> {
        {
            let state = self.state();
            let mine = state.downloads.values();
            let pending = mine.filter(|download| download.tab_id == tab_id).count();
            // Tauri only tells the address of the one that ended: two of the same, as in a double
            // click, couldn't be told apart.
            if state.downloads.contains_key(url) || pending >= MAX_PENDING {
                return None;
            }
        }
        let chat_id = self.chat_of(tab_id)?;
        let workspace_id = self.workspace_of(&chat_id).ok()?;
        let app = self.app.state::<Arc<Dupla>>();
        let folder = app.downloads(&workspace_id).ok()?;
        Some(Download {
            tab_id: tab_id.to_string(),
            chat_id,
            workspace_id,
            name: original_name(suggested)?,
            place: folder.join(Uuid::new_v4().to_string()),
        })
    }

    fn end_download(&self, download: Download, is_complete: bool) {
        let tabs = self.clone();
        tauri::async_runtime::spawn(async move {
            let app = tabs.app.state::<Arc<Dupla>>();
            let Download {
                tab_id,
                chat_id,
                workspace_id,
                name,
                place,
            } = download;
            let path = if is_complete {
                app.keep_download(&workspace_id, &place, &name)
                    .inspect_err(|error| tracing::warn!(%error, "Could not keep a download"))
                    .ok()
            } else {
                None
            };
            if path.is_none() {
                let _ = std::fs::remove_file(place);
            }
            emit(
                &tabs.app,
                AppEvent::Downloaded {
                    chat_id,
                    name,
                    path,
                },
            );
            // A link that opened a tab only to download has nothing to show there.
            if tabs.is_empty_popup(&tab_id) {
                let _ = dupla_core::browser::Browser::close(&tabs, &tab_id).await;
            }
        });
    }
}

/// The name the page gave. Tauri proposes a place in the person's downloads, with a number when
/// there is another one there: `menu (1).pdf`.
fn original_name(suggested: &Path) -> Option<String> {
    let name = suggested.file_name()?.to_str()?;
    let without_number = || {
        let (stem, extension) = name.split_once('.').unwrap_or((name, ""));
        let (stem, number) = stem.rsplit_once(" (")?;
        number.strip_suffix(')')?.parse::<u32>().ok()?;
        let dot = if extension.is_empty() { "" } else { "." };
        let original = format!("{stem}{dot}{extension}");
        suggested
            .with_file_name(&original)
            .exists()
            .then_some(original)
    };
    Some(without_number().unwrap_or_else(|| name.to_string()))
}
