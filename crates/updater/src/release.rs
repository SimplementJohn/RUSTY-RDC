use std::io::{self, Read};
use std::time::Duration;

use reqwest::blocking::{Client, Response};
use semver::Version;
use serde::Deserialize;

use crate::{Error, PUBLIC_KEY, signature};

/// The newest full release: GitHub leaves drafts and pre-releases out of this address.
const LATEST: &str = "https://api.github.com/repos/SimplementJohn/RUSTY-RDC/releases/latest";
const MAX_PROGRAM: u64 = 256 * 1024 * 1024;
const MAX_TEXT: u64 = 4 * 1024 * 1024;
/// The signature names it: a program for one system is never taken for another.
const ARCH: &str = match (cfg!(windows), cfg!(target_arch = "aarch64")) {
    (true, true) => "arm64",
    (true, false) => "x64",
    (false, true) => "linux-arm64",
    (false, false) => "linux-x64",
};

fn file_name(version: &Version) -> String {
    if cfg!(windows) {
        format!("rusty-rdc-{version}-windows-{ARCH}.exe")
    } else {
        format!("rusty-rdc-{version}-{ARCH}.AppImage")
    }
}

/// A release newer than the running version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    program: String,
    signature: String,
}

#[derive(Deserialize)]
struct Feed {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn client() -> Result<Client, Error> {
    // Fails when the session engine installed it first, which is as good.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    Ok(Client::builder()
        .https_only(true)
        .user_agent(concat!("rusty-rdc/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(600))
        .build()?)
}

/// What arrived so far, and the size of the whole file if the server says it.
pub type Progress<'a> = &'a dyn Fn(u64, Option<u64>);

/// Tells how much was read.
struct Told<'a, R> {
    from: R,
    received: u64,
    total: Option<u64>,
    progress: Progress<'a>,
}

impl<R: Read> Read for Told<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.from.read(buffer)?;
        self.received += count as u64;
        (self.progress)(self.received, self.total);
        Ok(count)
    }
}

fn read(response: Response, limit: u64, progress: Progress) -> Result<Vec<u8>, Error> {
    let response = response.error_for_status()?;
    let mut bytes = Vec::new();
    Told {
        received: 0,
        total: response.content_length(),
        progress,
        from: response,
    }
    .take(limit + 1)
    .read_to_end(&mut bytes)
    .map_err(|error| Error::Feed(error.to_string()))?;
    if bytes.len() as u64 > limit {
        return Err(Error::Feed("the file is too large".into()));
    }
    Ok(bytes)
}

/// `None`: `running` is the newest version, or nothing was released yet.
pub fn check(running: &str) -> Result<Option<Release>, Error> {
    let response = client()?
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    newer(running, &read(response, MAX_TEXT, &|_, _| ())?)
}

fn newer(running: &str, feed: &[u8]) -> Result<Option<Release>, Error> {
    let bad = |error: &dyn std::fmt::Display| Error::Feed(error.to_string());
    let running = Version::parse(running).map_err(|error| bad(&error))?;
    let feed: Feed = serde_json::from_slice(feed).map_err(|error| bad(&error))?;
    let tag = feed.tag_name.strip_prefix('v').unwrap_or(&feed.tag_name);
    let version = Version::parse(tag).map_err(|error| bad(&error))?;
    if version <= running {
        return Ok(None);
    }
    let name = file_name(&version);
    let url = |name: &str| {
        feed.assets
            .iter()
            .find(|asset| asset.name == name)
            .map(|asset| asset.browser_download_url.clone())
            .ok_or_else(|| Error::Feed(format!("{name} is missing from the release")))
    };
    Ok(Some(Release {
        program: url(&name)?,
        signature: url(&format!("{name}.sig"))?,
        version,
    }))
}

/// The new program, only once its signature is verified. `progress` is about the program, not its signature.
pub fn download(release: &Release, progress: Progress) -> Result<Vec<u8>, Error> {
    let client = client()?;
    let signature = read(client.get(&release.signature).send()?, MAX_TEXT, &|_, _| ())?;
    let signature = String::from_utf8(signature).map_err(|_| Error::Signature)?;
    let program = read(client.get(&release.program).send()?, MAX_PROGRAM, progress)?;
    signature::verify(PUBLIC_KEY, &release.version, ARCH, &program, &signature)?;
    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(tag: &str, names: &[String]) -> Vec<u8> {
        let assets: Vec<_> = names
            .iter()
            .map(
                |name| serde_json::json!({ "name": name, "browser_download_url": format!("https://x.example/{name}") }),
            )
            .collect();
        serde_json::to_vec(&serde_json::json!({ "tag_name": tag, "assets": assets })).unwrap()
    }

    fn names(version: &str) -> [String; 2] {
        let name = file_name(&Version::parse(version).unwrap());
        [name.clone(), format!("{name}.sig")]
    }

    #[test]
    fn the_progress_ends_with_the_file() {
        let told = std::cell::RefCell::new(Vec::new());
        let file = vec![7; 100_000];
        let mut bytes = Vec::new();
        Told {
            from: file.as_slice(),
            received: 0,
            total: Some(100_000),
            progress: &|received, total| told.borrow_mut().push((received, total)),
        }
        .read_to_end(&mut bytes)
        .unwrap();
        assert_eq!(bytes, file);
        let told = told.borrow();
        assert!(told.len() > 1 && told.is_sorted());
        assert_eq!(told.last(), Some(&(100_000, Some(100_000))));
    }

    #[test]
    fn only_a_higher_version_is_an_update() {
        assert_eq!(
            newer("0.2.0", &feed("v0.10.0", &names("0.10.0")))
                .unwrap()
                .unwrap()
                .version,
            Version::new(0, 10, 0)
        );
        assert!(newer("0.10.0", &feed("v0.10.0", &names("0.10.0"))).unwrap().is_none());
        assert!(newer("0.10.0", &feed("v0.2.0", &names("0.2.0"))).unwrap().is_none());
        assert!(newer("0.2.0-rc.1", &feed("v0.2.0", &names("0.2.0"))).unwrap().is_some());
    }

    #[test]
    fn an_incomplete_or_foreign_feed_is_an_error() {
        assert!(newer("0.1.0", &feed("v0.2.0", &names("0.2.0")[..1])).is_err());
        assert!(newer("0.1.0", &feed("latest", &[])).is_err());
        assert!(newer("0.1.0", b"<html>").is_err());
    }
}
