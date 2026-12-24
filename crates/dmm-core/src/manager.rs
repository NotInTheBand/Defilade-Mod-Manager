//! Whether a newer version of this app is out, on Nexus Mods or as a GitHub release.
//!
//! The two can be at different versions, so each is asked and reported on its own. Test
//! builds and drafts never count. Nothing is downloaded here: the person gets a link, or a
//! button that starts `upgrade`.

use crate::{
    updates::{ask, Upload, Uploads},
    Result,
};
use semver::Version;
use serde::Serialize;

pub const NEXUS_PAGE: &str = "https://www.nexusmods.com/defilade/mods/208?tab=files";
pub const GITHUB_PAGE: &str = "https://github.com/NotInTheBand/Defilade-Mod-Manager/releases";
const NEXUS_QUERY: &str =
    "{ modFiles(modId: 208, gameId: 11349) { name version category date sizeInBytes scannedV2 } }";
#[cfg(feature = "github")]
const GITHUB_API: &str =
    "https://api.github.com/repos/NotInTheBand/Defilade-Mod-Manager/releases?per_page=20";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Site {
    Nexus,
    #[cfg(feature = "github")]
    GitHub,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Newer {
    pub site: Site,
    #[serde(serialize_with = "as_text")]
    pub version: Version,
    /// Whether this app can install it when asked to. Otherwise the person gets a link.
    pub can_install: bool,
}

fn as_text<S: serde::Serializer>(version: &Version, s: S) -> std::result::Result<S::Ok, S::Error> {
    s.collect_str(version)
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Answer {
    /// Sites with a newer version than this one, newest first.
    pub newer: Vec<Newer>,
    /// Sites that couldn't be asked.
    pub failed: Vec<Site>,
}

pub fn check(app_version: &str) -> Result<Answer> {
    let ours = version(app_version).ok_or("This version has no number")?;
    let answers = [
        (Site::Nexus, nexus(app_version)),
        #[cfg(feature = "github")]
        (Site::GitHub, github()),
    ];
    #[allow(unused_mut)]
    let mut answer = judge(&ours, answers);
    #[cfg(feature = "github")]
    if crate::upgrade::Place::find().is_some() {
        let ours = answer.newer.iter_mut().filter(|n| n.site == Site::GitHub);
        ours.for_each(|n| n.can_install = true);
    }
    Ok(answer)
}

fn judge(
    ours: &Version,
    answers: impl IntoIterator<Item = (Site, Result<Option<Version>>)>,
) -> Answer {
    let (mut newer, mut failed) = (vec![], vec![]);
    for (site, answer) in answers {
        match answer {
            Ok(Some(version)) if version > *ours => newer.push(Newer {
                site,
                version,
                can_install: false,
            }),
            Ok(_) => {}
            Err(_) => failed.push(site),
        }
    }
    newer.sort_by(|a, b| b.version.cmp(&a.version));
    Answer { newer, failed }
}

fn nexus(app_version: &str) -> Result<Option<Version>> {
    let uploads: Uploads = ask(NEXUS_QUERY, app_version)?;
    Ok(newest_upload(&uploads, std::env::consts::OS))
}

/// The files are called "Defilade Mod Management 0.5.0 Windows", so skip other systems' ones.
fn newest_upload(uploads: &Uploads, os: &str) -> Option<Version> {
    let ours = if os == "macos" { "mac" } else { os };
    let fits = |name: &str| {
        let name = name.to_lowercase();
        name.contains(ours) || !["windows", "mac", "linux"].iter().any(|s| name.contains(s))
    };
    // Nobody can download a file that the virus scan holds back.
    let there = |u: &&Upload| u.is_live() && !u.is_quarantined();
    let live = uploads.mod_files.iter().filter(there);
    live.filter(|u| fits(&u.name))
        .filter_map(|u| released(u.version.as_deref()?))
        .max()
}

#[cfg(feature = "github")]
#[derive(serde::Deserialize)]
pub(crate) struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// A file of a release.
#[cfg(feature = "github")]
#[derive(Clone, serde::Deserialize)]
pub(crate) struct Asset {
    pub name: String,
    pub size: u64,
    /// GitHub works this out itself when the file is uploaded, as in "sha256:1f0c...".
    pub digest: Option<String>,
    pub browser_download_url: String,
}

#[cfg(feature = "github")]
fn github() -> Result<Option<Version>> {
    Ok(newest_release(releases()?).map(|(version, _)| version))
}

#[cfg(feature = "github")]
pub(crate) fn releases() -> Result<Vec<Release>> {
    crate::updates::get(GITHUB_API)
}

#[cfg(feature = "github")]
pub(crate) fn newest_release(releases: Vec<Release>) -> Option<(Version, Release)> {
    let public = releases.into_iter().filter(|r| !r.draft && !r.prerelease);
    public
        .filter_map(|r| Some((released(&r.tag_name)?, r)))
        .max_by(|a, b| a.0.cmp(&b.0))
}

fn released(text: &str) -> Option<Version> {
    version(text).filter(|v| v.pre.is_empty())
}

/// Also reads "v0.6.0" and "0.6", since version fields are filled in by hand.
pub(crate) fn version(text: &str) -> Option<Version> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let end = text.find(['-', '+']).unwrap_or(text.len());
    let (numbers, rest) = text.split_at(end);
    let missing = 2usize.saturating_sub(numbers.matches('.').count());
    format!("{numbers}{}{rest}", ".0".repeat(missing))
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        version(text).unwrap()
    }

    #[test]
    fn compares_versions() {
        let sorted = [
            "0.5.0",
            "0.6.0-test.3",
            "0.6.0-test.10",
            "0.6",
            "v0.6.1",
            "0.9.0",
            "0.10.0",
            "1.0",
        ];
        assert!(sorted.windows(2).all(|w| v(w[0]) < v(w[1])));
        assert_eq!(version("soon"), None);
        assert_eq!(version(""), None);
        assert_eq!(released("0.6.0-test.3"), None);
    }

    #[test]
    fn finds_the_newest_upload_for_this_system() {
        let upload = |name: &str, version: &str, category: &str| Upload {
            name: format!("Defilade Mod Management {name}"),
            version: Some(version.into()),
            category: category.into(),
            date: 0,
            size_in_bytes: None,
            scan: None,
        };
        let mut uploads = Uploads {
            mod_files: vec![
                upload("0.5.0 Windows", "0.5.0", "OLD_VERSION"),
                upload("0.10.0 Windows", "0.10.0", "MAIN"),
                upload("0.9.0 Mac", "0.9.0", "MAIN"),
                upload("0.11.0 Windows", "0.11.0", "REMOVED"),
                upload("0.12.0 Windows", "0.12.0-test.1", "MAIN"),
            ],
        };
        assert_eq!(newest_upload(&uploads, "windows"), Some(v("0.10.0")));
        assert_eq!(newest_upload(&uploads, "macos"), Some(v("0.9.0")));
        assert_eq!(newest_upload(&uploads, "linux"), None);
        uploads.mod_files[1].scan = Some("QUARANTINED".into());
        assert_eq!(newest_upload(&uploads, "windows"), None);
    }

    #[cfg(feature = "github")]
    #[test]
    fn skips_drafts_and_test_releases() {
        let release = |tag: &str, draft, prerelease| Release {
            tag_name: tag.into(),
            draft,
            prerelease,
            assets: vec![],
        };
        let newest = |releases| newest_release(releases).map(|(version, _)| version);
        assert_eq!(newest(vec![]), None);
        let releases = vec![
            release("v0.9.0", false, false),
            release("v0.10.0", false, false),
            release("v0.11.0", true, false),
            release("v0.12.0", false, true),
            release("v0.13.0-test.1", false, false),
            release("nightly", false, false),
        ];
        assert_eq!(newest(releases), Some(v("0.10.0")));
    }

    #[cfg(feature = "github")]
    #[test]
    fn reports_each_site() {
        let judge = |ours, nexus, github| {
            let answer = judge(&v(ours), [(Site::Nexus, nexus), (Site::GitHub, github)]);
            let newer = answer.newer.into_iter();
            let newer: Vec<_> = newer.map(|n| (n.site, n.version.to_string())).collect();
            (newer, answer.failed)
        };
        let found = |text| Ok(Some(v(text)));
        let nexus = |text: &str| (Site::Nexus, text.to_string());
        let github = |text: &str| (Site::GitHub, text.to_string());

        assert_eq!(judge("0.6.0", found("0.6.0"), Ok(None)), (vec![], vec![]));
        // Someone with a test build hears about the real one, but not about an older one.
        assert_eq!(
            judge("0.6.0-test.3", found("0.6.0"), found("0.5.0")),
            (vec![nexus("0.6.0")], vec![])
        );
        assert_eq!(
            judge("0.5.0", found("0.6.0"), found("0.7.0")),
            (vec![github("0.7.0"), nexus("0.6.0")], vec![])
        );
        // One site being down doesn't hide the other.
        assert_eq!(
            judge("0.5.0", Err("down".into()), found("0.6.0")),
            (vec![github("0.6.0")], vec![Site::Nexus])
        );
    }
}
