//! HTTP rules shared by everything that talks to a provider.

use std::net::IpAddr;
use std::time::Duration;

use futures_util::StreamExt as _;
use rustls::crypto::{CryptoProvider, ring};
use url::Url;

use crate::error::{AppError, ErrorCode, Result};
use crate::identity::{APP_ID, APP_VERSION};

/// A client that never follows redirects: a redirect could carry a credential to another host.
/// The system decides which certificates are good: a new Windows has almost none, and brings each
/// one when somebody asks for it.
pub fn client() -> Result<reqwest::Client> {
    if CryptoProvider::get_default().is_none() {
        // The same one that looks for updates. It fails only if somebody else just did it.
        #[expect(deprecated)]
        let _ = ring::default_provider().install_default();
    }
    reqwest::Client::builder()
        .user_agent(format!("{APP_ID}/{APP_VERSION}"))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(AppError::internal)
}

/// Accepts `https`, and `http` only on this computer (for development).
pub fn trusted_url(text: &str) -> Result<Url> {
    let url = Url::parse(text).map_err(|_| AppError::new(ErrorCode::InvalidUrl, text))?;
    let has_credentials = !url.username().is_empty() || url.password().is_some();
    if has_credentials || !(url.scheme() == "https" || is_local(&url)) || url.host().is_none() {
        return Err(AppError::new(ErrorCode::InvalidUrl, text));
    }
    Ok(url)
}

/// `http` on this computer.
pub fn is_local(url: &Url) -> bool {
    url.scheme() == "http"
        && url.host_str().is_some_and(|host| {
            host == "localhost"
                || host
                    .trim_matches(['[', ']'])
                    .parse::<IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        })
}

/// A question to a provider. It isn't sent yet.
pub fn get(client: &reqwest::Client, url: &Url) -> reqwest::RequestBuilder {
    client.get(url.clone()).timeout(Duration::from_secs(20))
}

/// The body of an answer that went well.
pub async fn read_success(response: reqwest::Response, max: usize) -> Result<Vec<u8>> {
    if !response.status().is_success() {
        let detail = format!("{} answered {}", response.url(), response.status());
        return Err(AppError::new(ErrorCode::ProviderUnreachable, detail));
    }
    read_limited(response, max).await
}

pub async fn read_limited(response: reqwest::Response, max: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(unreachable)?;
        if bytes.len() + chunk.len() > max {
            return Err(AppError::new(
                ErrorCode::ProviderUnreachable,
                format!("answer larger than {max} bytes"),
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub fn unreachable(error: reqwest::Error) -> AppError {
    // `without_url`: an authorization URL can carry personal data.
    AppError::new(
        ErrorCode::ProviderUnreachable,
        error.without_url().to_string(),
    )
}
