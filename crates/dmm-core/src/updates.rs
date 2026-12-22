//! Checks Nexus Mods for a newer DefiladeSE.
//!
//! Nexus numbers its uploads 1, 2, 3 while DefiladeSE calls itself 1.1.3, so the two can't
//! be compared directly. Instead the installed copy is given a date: that of the upload
//! whose size matches the .zip it was installed from or, for copies installed by hand, that
//! of the newest version this app knows about. A later upload means there is an update.
//!
//! The lookup is public: no account, and nothing about the player is sent.
//!
//! Every connection this app makes goes through `ask`, `get` and `fetch` here.

use crate::{
    extender,
    game::{Build, Game},
    Result,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::time::Duration;

const API: &str = "https://api.nexusmods.com/v2/graphql";
const QUERY: &str =
    "{ modFiles(modId: 3, gameId: 11349) { name version category date sizeInBytes scannedV2 } }";

/// The newest version when this app was built, and when it was uploaded.
const KNOWN_VERSION: &str = "1.1.3";
const KNOWN_DATE: i64 = 1_797_353_990;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum Check {
    Current,
    /// `published` is in seconds since 1970.
    Outdated {
        published: i64,
    },
    /// Nothing says which upload the installed copy came from.
    Unknown,
}

#[derive(Deserialize)]
struct Reply<T> {
    data: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Uploads {
    pub mod_files: Vec<Upload>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Upload {
    pub name: String,
    pub version: Option<String>,
    pub category: String,
    pub date: i64,
    /// Nexus sends this number as text, and it can be missing.
    pub size_in_bytes: Option<String>,
    /// What Nexus's virus scan made of it.
    #[serde(default, rename = "scannedV2")]
    pub scan: Option<String>,
}

impl Upload {
    /// Still offered for download, and not marked as replaced.
    pub fn is_live(&self) -> bool {
        !matches!(
            self.category.as_str(),
            "OLD_VERSION" | "ARCHIVED" | "REMOVED" | "DELETED"
        )
    }

    /// Nexus stops the download of a file that its virus scan flags.
    pub fn is_quarantined(&self) -> bool {
        self.scan.as_deref() == Some("QUARANTINED")
    }
}

/// `redirects` is how often the site may send us on to another address.
fn agent(redirects: u32) -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(redirects)
        .timeout_global(Some(Duration::from_secs(15)))
        .https_only(true)
        .build()
        .into()
}

/// Sends one public query to Nexus Mods.
pub(crate) fn ask<T: DeserializeOwned>(query: &str, app_version: &str) -> Result<T> {
    // None, because we say that nothing but Nexus Mods is asked.
    let reply: Reply<T> = agent(0)
        .post(API)
        .header("Application-Name", "Defilade Mod Management")
        .header("Application-Version", app_version)
        .send_json(serde_json::json!({ "query": query }))
        .and_then(|mut r| r.body_mut().read_json())
        .map_err(|e| format!("Could not check Nexus Mods: {e}"))?;
    Ok(reply.data)
}

/// Reads public JSON from GitHub, which wants the name of the program asking.
#[cfg(feature = "github")]
pub(crate) fn get<T: DeserializeOwned>(url: &str) -> Result<T> {
    // GitHub sends on when a repository gets another name.
    agent(3)
        .get(url)
        .header("User-Agent", "Defilade-Mod-Management")
        .call()
        .and_then(|mut r| r.body_mut().read_json())
        .map_err(|e| format!("Could not check GitHub: {e}"))
}

/// Opens a file of a release on GitHub, for `upgrade`. Reading more than `size` fails.
#[cfg(feature = "github")]
pub(crate) fn fetch(url: &str, size: u64) -> Result<impl std::io::Read> {
    // GitHub keeps the files on another address and sends us on to it.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(3)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        // Enough for the biggest file on a slow connection.
        .timeout_recv_body(Some(Duration::from_secs(30 * 60)))
        .https_only(true)
        .build()
        .into();
    let reply = agent
        .get(url)
        .header("User-Agent", "Defilade-Mod-Management")
        .call()
        .map_err(|e| format!("Could not download the update: {e}"))?;
    Ok(reply.into_body().into_with_config().limit(size).reader())
}

pub fn check(game: &Game, app_version: &str) -> Result<Check> {
    let version = extender::version(game).ok_or("DefiladeSE isn't installed")?;
    let data: Uploads = ask(QUERY, app_version)?;
    let size = extender::installed_zip_size(game);
    Ok(judge(&data.mod_files, &version, size, game.build))
}

fn judge(uploads: &[Upload], version: &str, zip_size: Option<u64>, build: Build) -> Check {
    let mine = || {
        uploads
            .iter()
            .filter(|u| u.name.to_lowercase().contains("mac") == (build == Build::Mac))
    };
    let newest = mine()
        .filter(|u| matches!(u.category.as_str(), "MAIN" | "OPTIONAL" | "UPDATE"))
        .filter(|u| !u.is_quarantined())
        .map(|u| u.date)
        .max();
    let from_zip = zip_size.and_then(|size| {
        mine()
            .filter(|u| u.size_in_bytes.as_deref() == Some(&size.to_string()))
            .map(|u| u.date)
            .max()
    });
    let have = from_zip.or_else(|| match numbers(version).cmp(&numbers(KNOWN_VERSION)) {
        std::cmp::Ordering::Less => Some(0),
        std::cmp::Ordering::Equal => Some(KNOWN_DATE),
        std::cmp::Ordering::Greater => None,
    });
    match (have, newest) {
        (Some(have), Some(newest)) if newest > have => Check::Outdated { published: newest },
        (Some(_), Some(_)) => Check::Current,
        _ => Check::Unknown,
    }
}

fn numbers(version: &str) -> Vec<u32> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload(name: &str, category: &str, date: i64, size: &str) -> Upload {
        Upload {
            name: name.into(),
            version: None,
            category: category.into(),
            date,
            size_in_bytes: Some(size.into()),
            scan: None,
        }
    }

    #[test]
    fn dates_the_installed_copy() {
        let later = KNOWN_DATE + 1000;
        let old = vec![
            upload("DefiladeSE Release", "OLD_VERSION", KNOWN_DATE - 50, "10"),
            upload("DefiladeSE Release", "MAIN", KNOWN_DATE - 9, "20"),
            upload("DefiladeSE MacOS Release", "OPTIONAL", KNOWN_DATE, "30"),
        ];
        let mut new = vec![upload("DefiladeSE Release", "MAIN", later, "40")];
        new.push(upload(
            "DefiladeSE Release",
            "OLD_VERSION",
            KNOWN_DATE - 9,
            "20",
        ));
        let (win, outdated) = (Build::Windows, Check::Outdated { published: later });

        // Installed by this app.
        assert_eq!(judge(&old, "1.1.3", Some(20), win), Check::Current);
        assert_eq!(judge(&new, "1.1.3", Some(20), win), outdated);
        assert_eq!(judge(&new, "1.2", Some(40), win), Check::Current);
        // Installed by hand.
        assert_eq!(judge(&old, "1.1.3", None, win), Check::Current);
        assert_eq!(judge(&new, "1.1.3", None, win), outdated);
        assert_eq!(judge(&new, "1.0.9", None, win), outdated);
        assert_eq!(judge(&new, "1.10", None, win), Check::Unknown);
        // A Mac upload says nothing about Windows, and the other way round.
        assert_eq!(judge(&old, "1.1.3", None, Build::Mac), Check::Current);
        assert_eq!(judge(&new, "1.1.3", None, Build::Mac), Check::Unknown);
    }
}
