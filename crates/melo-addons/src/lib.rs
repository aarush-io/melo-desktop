//! Add-ons: HTTPS servers the listener adds, which Melo asks for tracks and plays the audio
//! they point to. The protocol is Melo for Android's (its `docs/ADDONS.md`): three JSON
//! endpoints, `/manifest.json`, `/search?q=` and `/stream/{id}`. Nothing an add-on sends is
//! ever run; it can only answer with data.

pub mod client;
pub mod fetch;
pub mod matcher;
pub mod models;
pub mod resolve;

use serde::{Deserialize, Serialize};

pub use client::{Client, Fetch, Tier, normalize_base};
pub use matcher::Target;
pub use models::{Format, Manifest, QualityOption, Stream, Track, Transport};
pub use resolve::{Ask, Resolved, SizeOf, Source};

/// Why an add-on couldn't be used, so the screen can say it plainly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    BadAddress,
    NotAnAddon,
    NoSearch,
    NoManifest,
    EmptyAnswer,
    NeedsAttestation,
    NotFound,
    Refused(u16),
    Unavailable(String),
    Unreadable(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::BadAddress => f.write_str("An add-on's address must start with https://."),
            Error::NotAnAddon => f.write_str("That address isn't a Melo add-on."),
            Error::NoSearch => f.write_str("That add-on can't search, which Melo needs."),
            Error::NoManifest => f.write_str("There's no add-on at that address."),
            Error::EmptyAnswer => f.write_str("The add-on sent an empty answer."),
            Error::NeedsAttestation => {
                f.write_str("That add-on only works with one particular app, not Melo.")
            }
            Error::NotFound => f.write_str("The add-on doesn't have that."),
            Error::Refused(status) => write!(f, "The add-on refused (HTTP {status})."),
            Error::Unavailable(why) => write!(f, "The add-on isn't answering right now ({why})."),
            Error::Unreadable(why) => write!(f, "The add-on's answer couldn't be read ({why})."),
        }
    }
}

impl std::error::Error for Error {}

/// One add-on the listener added, stored as Melo for Android stores it, so backups carry
/// add-ons between the two. The address can hold a personal token: it is never logged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Addon {
    pub id: String,
    pub url: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// The `quality` value picked, or `None` for the add-on's first option.
    #[serde(default)]
    pub picked_quality: Option<String>,
    #[serde(default)]
    pub quality_options: Vec<QualityOption>,
    #[serde(default = "yes")]
    pub allow_downloads: bool,
    /// Only for a lossless-capable output; the desktop always counts as one.
    #[serde(default)]
    pub needs_lossless_output: bool,
}

fn yes() -> bool {
    true
}

impl Addon {
    /// Takes in what a fresh manifest says, keeping the listener's own choices.
    pub fn refresh(&mut self, manifest: &Manifest) {
        self.name = manifest.display_name().to_owned();
        self.version = manifest.version.clone();
        self.quality_options = manifest.quality_options();
        if let Some(picked) = &self.picked_quality
            && !self.quality_options.iter().any(|o| &o.value == picked)
        {
            self.picked_quality = None;
        }
        self.allow_downloads = manifest.downloads_allowed();
        self.needs_lossless_output = manifest.needs_lossless_output();
    }
}

/// Scheme and host only: add-on addresses often carry a personal token in the path.
pub fn redact(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            let host = host.rsplit('@').next().unwrap_or(host);
            format!("{scheme}://{host}/***")
        }
        None => "***".into(),
    }
}

/// The host of an https address, which an add-on with no manifest is named after.
pub fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    (!host.is_empty()).then(|| host.to_owned())
}

/// What the add-on at `url` says it is. One that never published a manifest is still taken
/// when its search answers, named after its host.
pub fn identify<F: Fetch>(client: &Client<F>) -> Result<Manifest, Error> {
    let host = https_host(client.base()).ok_or(Error::BadAddress)?;
    let manifest = match client.manifest() {
        Ok(m) => m,
        Err(Error::NoManifest) => {
            client.probe_search().map_err(|_| Error::NoManifest)?;
            Manifest {
                id: host.clone(),
                name: host,
                resources: vec!["search".into(), "stream".into()],
                ..Manifest::default()
            }
        }
        Err(e) => return Err(e),
    };
    if manifest.needs_attestation() {
        return Err(Error::NeedsAttestation);
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests;
