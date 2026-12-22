//! What changed in each version of this app, from `CHANGELOG.md`, which is built in.

use serde::Serialize;

const TEXT: &str = include_str!("../../../CHANGELOG.md");

#[derive(Debug, PartialEq, Serialize)]
pub struct Entry {
    pub version: String,
    /// The day it came out, as `2026-12-31`. None if it isn't out yet.
    pub date: Option<String>,
    pub changes: Vec<String>,
}

/// Newest first.
pub fn entries() -> Vec<Entry> {
    read(TEXT)
}

fn read(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = vec![];
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            let (version, date) = match title.split_once(" (") {
                Some((version, date)) => (version, Some(date.trim_end().trim_end_matches(')'))),
                None => (title, None),
            };
            entries.push(Entry {
                version: version.trim().into(),
                date: date.map(Into::into),
                changes: vec![],
            });
        } else if let (Some(entry), Some(change)) = (entries.last_mut(), line.strip_prefix("- ")) {
            entry.changes.push(change.trim().into());
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use semver::Version;

    #[test]
    fn reads_versions_and_changes() {
        let entries =
            read("# Title\n- not a change\n\n## 0.2.0\n\n- B\r\n- C\n## 0.1.0 (2026-01-02)\n- A\n");
        let entry = |version: &str, date: Option<&str>, changes: &[&str]| Entry {
            version: version.into(),
            date: date.map(Into::into),
            changes: changes.iter().map(|c| c.to_string()).collect(),
        };
        assert_eq!(
            entries,
            [
                entry("0.2.0", None, &["B", "C"]),
                entry("0.1.0", Some("2026-01-02"), &["A"]),
            ]
        );
    }

    #[test]
    fn our_changelog_is_ready_for_this_version() {
        let entries = entries();
        let versions: Vec<Version> = entries
            .iter()
            .map(|e| e.version.parse().expect(&e.version))
            .collect();
        assert!(versions.windows(2).all(|v| v[0] > v[1]), "newest first");
        assert!(entries.iter().all(|e| !e.changes.is_empty()));
        // Only the newest can still be waiting to come out.
        assert!(entries.iter().skip(1).all(|e| e.date.is_some()));
        for date in entries.iter().filter_map(|e| e.date.as_ref()) {
            let shape = date.replace(|c: char| c.is_ascii_digit(), "0");
            assert_eq!(shape, "0000-00-00");
        }

        let mut app: Version = env!("CARGO_PKG_VERSION").parse().unwrap();
        let test_build = !app.pre.is_empty();
        app.pre = semver::Prerelease::EMPTY;
        if test_build {
            // The next version's entry starts with its first change.
            assert!(versions[0] <= app);
        } else {
            assert_eq!(app, versions[0], "add this version to CHANGELOG.md");
            assert!(entries[0].date.is_some(), "add its date to CHANGELOG.md");
        }
    }
}
