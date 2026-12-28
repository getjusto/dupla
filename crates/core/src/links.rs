//! Links that open the app to add a project:
//! `dupla://install?project=https://example.com/projects/1&code=ONE_TIME_CODE`, and
//! `&adminCode=ANOTHER_CODE` when the platform also signs in the browser.
//!
//! Someone pasting a link in the app can also paste the `https://` address of a project file
//! directly.

use url::Url;

use crate::http;
use crate::identity::URL_SCHEME;
use crate::model::InstallLink;

const MAX_CODE_LENGTH: usize = 512;

/// Strictly a `dupla://install` deep link from macOS.
pub fn parse_deep_link(link: &str) -> Option<InstallLink> {
    let url = Url::parse(link.trim()).ok()?;
    if url.scheme() != URL_SCHEME || url.host_str() != Some("install") {
        return None;
    }
    let parameter = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    let is_code = |code: &String| {
        (1..=MAX_CODE_LENGTH).contains(&code.len())
            && code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b))
    };
    Some(InstallLink {
        project: http::trusted_url(&parameter("project")?).ok()?.into(),
        code: parameter("code").filter(is_code),
        admin_code: parameter("adminCode").filter(is_code),
    })
}

/// Accepts either a `dupla://install` link or a direct `https://` address of a project file.
pub fn parse(link: &str) -> Option<InstallLink> {
    if let Some(parsed) = parse_deep_link(link) {
        return Some(parsed);
    }
    let url = http::trusted_url(link.trim()).ok()?;
    Some(InstallLink {
        project: url.into(),
        code: None,
        admin_code: None,
    })
}
