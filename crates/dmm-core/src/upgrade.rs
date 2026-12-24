//! Replaces this app with a newer release from GitHub, once the person presses Update.
//!
//! The app downloads the file for its own kind of install, compares it with the checksum
//! GitHub gives for it, and gets everything ready while its window is still open, so most
//! things that can go wrong leave the installed copy untouched. It then starts a helper (this
//! program again, with `FINISH`) and closes. The helper keeps the old version until the new
//! one has shown its window, and puts it back if that doesn't happen.
//!
//! The checksum shows that the file is what was published on our page. It doesn't protect
//! against someone who can publish there; only a signature with a key kept elsewhere would.

use crate::{
    ctx,
    manager::{self, Asset, Release},
    updates, write_json, Result,
};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, thread};
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System};

/// `defilade-mod-manager --finish-update <work folder>` runs `finish` instead of the app.
pub const FINISH: &str = "--finish-update";
/// How the helper starts the app afterwards. The work folder follows.
pub const UPDATED: &str = "--updated";
pub const NOT_UPDATED: &str = "--not-updated";

const OURS: &str = "https://github.com/NotInTheBand/";
/// Far more than any of our files, so a mistake can't fill the disk.
const LARGEST: u64 = 500 << 20;

// What is in the work folder.
const LOCK: &str = "lock";
const JOB: &str = "job.json";
const READY: &str = "ready";
const STARTED: &str = "started";
const PROBLEM: &str = "problem.txt";

/// How this copy was installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Kind {
    /// With our installer.
    Windows,
    /// `Defilade Mod Management.app`.
    Mac,
    AppImage,
}

/// The installed copy that gets replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    kind: Kind,
    /// The program file, or the whole `.app`.
    target: PathBuf,
}

impl Place {
    /// Where this app is installed. None if it can't replace itself: a `.deb` belongs to the
    /// system, and a loose program file is a test build.
    pub fn find() -> Option<Place> {
        let exe = std::env::current_exe().ok()?;
        // The variables stay set for programs that some other AppImage starts.
        let inside = std::env::var_os("APPDIR").is_some_and(|dir| exe.starts_with(dir));
        let image = std::env::var_os("APPIMAGE").filter(|_| inside);
        match image {
            Some(file) => Place::of_image(Path::new(&file)),
            None => Place::of_program(&exe),
        }
    }

    pub fn of_image(file: &Path) -> Option<Place> {
        // The file itself, if people start it through a link.
        let target = file.canonicalize().ok()?;
        Some(Place {
            kind: Kind::AppImage,
            target,
        })
    }

    pub fn of_program(exe: &Path) -> Option<Place> {
        let dir = exe.parent()?;
        if dir.ends_with("Contents/MacOS") {
            let target = dir.parent()?.parent()?.to_path_buf();
            // Opened from the disk image, or moved out of sight by macOS until the person
            // moves the app themselves. Neither is where the app is kept.
            let fixed = !target.starts_with("/Volumes")
                && !target.iter().any(|part| part == "AppTranslocation");
            return fixed.then_some(Place {
                kind: Kind::Mac,
                target,
            });
        }
        let installed = cfg!(windows) && dir.join("uninstall.exe").is_file();
        installed.then(|| Place {
            kind: Kind::Windows,
            target: exe.to_path_buf(),
        })
    }

    /// How the names of the files for this kind of install end.
    fn suffix(&self) -> &'static str {
        match self.kind {
            Kind::Windows => "windows-setup.exe",
            Kind::Mac => "mac.dmg",
            Kind::AppImage => "linux.AppImage",
        }
    }

    /// Beside the installed copy, so that files can move between them in one step. It also
    /// shows early on whether we may write there.
    fn work(&self) -> PathBuf {
        self.target.with_file_name(".dmm-update")
    }

    fn file(&self, name: &str) -> PathBuf {
        self.work().join(name)
    }

    fn download(&self) -> PathBuf {
        self.file(match self.kind {
            Kind::Windows => "setup.exe",
            Kind::Mac => "new.dmg",
            Kind::AppImage => "new",
        })
    }

    fn old(&self) -> PathBuf {
        self.file(match self.kind {
            Kind::Windows => "old.exe",
            Kind::Mac => "old.app",
            Kind::AppImage => "old",
        })
    }

    fn program(&self) -> Result<PathBuf> {
        if self.kind != Kind::Mac {
            return Ok(self.target.clone());
        }
        let dir = self.target.join("Contents/MacOS");
        let mut files = ctx(fs::read_dir(dir), "Could not open the app")?.flatten();
        let first = files.next().ok_or("The app has no program in it")?;
        Ok(first.path())
    }
}

fn lock(work: &Path) -> Option<fs::File> {
    let file = fs::File::create(work.join(LOCK)).ok()?;
    file.try_lock().ok().map(|()| file)
}

/// Whether the helper, or a window that is downloading, is at work on this copy.
pub fn under_way(place: &Place) -> bool {
    fs::File::open(place.file(LOCK))
        .is_ok_and(|file| matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock)))
}

/// Removes what an update left behind, unless one is under way.
pub fn clean(place: &Place) {
    let work = place.work();
    if work.is_dir() && lock(&work).is_some() {
        let _ = fs::remove_dir_all(work);
    }
}

/// A downloaded and checked file.
pub struct Download {
    place: Place,
    lock: fs::File,
}

/// Gets the newest release for this kind of install. `progress` hears how many bytes of how
/// many are there.
pub fn download(
    place: &Place,
    app_version: &str,
    progress: impl FnMut(u64, u64),
) -> Result<Download> {
    let ours = manager::version(app_version).ok_or("This version has no number")?;
    let asset = pick(manager::releases()?, &ours, place.suffix())?;
    let sum = checksum(&asset)?;
    let lock = begin(place)?;
    let from = updates::fetch(&asset.browser_download_url, asset.size)?;
    save(from, &place.download(), asset.size, &sum, progress)?;
    Ok(Download {
        place: place.clone(),
        lock,
    })
}

/// The file for this kind of install in the newest release.
fn pick(releases: Vec<Release>, ours: &Version, suffix: &str) -> Result<Asset> {
    let newest = manager::newest_release(releases).filter(|(version, _)| version > ours);
    let (version, release) = newest.ok_or("There is no newer version on GitHub")?;
    let name = format!("Defilade-Mod-Management-{version}-{suffix}");
    let asset = release.assets.into_iter().find(|a| a.name == name);
    let asset = asset.ok_or_else(|| format!("Version {version} has no file for this system"))?;
    if !asset.browser_download_url.starts_with(OURS) || asset.size > LARGEST {
        return Err("The file on GitHub isn't what it should be, so nothing was changed".into());
    }
    Ok(asset)
}

fn checksum(asset: &Asset) -> Result<String> {
    let sum = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"));
    let sum = sum.filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    sum.map(str::to_lowercase)
        .ok_or_else(|| "GitHub gives no checksum for the file, so it can't be checked".into())
}

/// Makes an empty work folder and takes the lock on it.
fn begin(place: &Place) -> Result<fs::File> {
    const WHAT: &str = "Could not write to the folder this app is in";
    let work = place.work();
    ctx(fs::create_dir_all(&work), WHAT)?;
    if lock(&work).is_none() {
        return Err("An update is already under way".into());
    }
    ctx(fs::remove_dir_all(&work), WHAT)?;
    ctx(fs::create_dir(&work), WHAT)?;
    lock(&work).ok_or_else(|| WHAT.into())
}

fn save(
    mut from: impl Read,
    to: &Path,
    size: u64,
    sum: &str,
    mut progress: impl FnMut(u64, u64),
) -> Result<()> {
    const WHAT: &str = "Could not download the update";
    let mut file = ctx(fs::File::create(to), WHAT)?;
    let (mut hash, mut got) = (Sha256::new(), 0);
    let mut part = vec![0; 64 << 10];
    loop {
        let n = ctx(from.read(&mut part), WHAT)?;
        if n == 0 {
            break;
        }
        ctx(file.write_all(&part[..n]), WHAT)?;
        hash.update(&part[..n]);
        got += n as u64;
        progress(got, size);
    }
    ctx(file.sync_all(), WHAT)?;
    drop(file);
    let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != size || found != sum {
        let _ = fs::remove_file(to);
        return Err("The download arrived damaged, so nothing was changed. Try again.".into());
    }
    Ok(())
}

impl Download {
    /// A file that is already here, for trying this out. Nothing checks it.
    pub fn from_file(place: &Place, file: &Path) -> Result<Download> {
        let lock = begin(place)?;
        ctx(fs::copy(file, place.download()), "Could not copy the file")?;
        Ok(Download {
            place: place.clone(),
            lock,
        })
    }

    /// Gets the new version ready and starts the helper, which waits for the process `app` to
    /// end. Once this returns, the app has to close.
    pub fn hand_over(self, app: u32) -> Result<()> {
        let Download { place, lock } = self;
        prepare(&place)?;
        let job = Job {
            place: place.clone(),
            app,
        };
        let json = serde_json::to_value(&job).map_err(|e| e.to_string())?;
        write_json(&place.file(JOB), &json, "Could not prepare the update")?;
        // Windows can't replace a program that runs, so there the helper is the copy.
        let helper = match place.kind {
            Kind::Windows => place.old(),
            _ => place.program()?,
        };
        drop(lock);
        let mut helper = start(&helper, FINISH, &place.work())
            .map_err(|e| format!("Could not start the update: {e}"))?;
        let begun = Instant::now();
        while !place.file(READY).exists() {
            let ended = helper.try_wait().is_ok_and(|s| s.is_some());
            if ended || begun.elapsed() > Duration::from_secs(20) {
                let _ = helper.kill();
                let _ = helper.wait();
                return Err("The part of the manager that installs the update didn't start, so nothing was changed. A virus scanner may have stopped it.".into());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}

/// Everything that can be done while the installed copy is still in use.
fn prepare(place: &Place) -> Result<()> {
    const KEEP: &str = "Could not keep a copy of this version";
    match place.kind {
        Kind::Windows => ctx(fs::copy(&place.target, place.old()), KEEP).map(drop),
        Kind::AppImage => {
            ctx(fs::copy(&place.target, place.old()), KEEP)?;
            // Including that it may be run.
            let mode = ctx(fs::metadata(&place.target), KEEP)?.permissions();
            ctx(fs::set_permissions(place.download(), mode), KEEP)
        }
        Kind::Mac => unpack_image(place),
    }
}

/// Copies the app out of the disk image.
fn unpack_image(place: &Place) -> Result<()> {
    const WHAT: &str = "Could not open the update";
    let (image, disk, new) = (place.download(), place.file("disk"), place.file("new.app"));
    ctx(fs::create_dir_all(&disk), WHAT)?;
    let quiet = ["-nobrowse", "-readonly", "-noautoopen", "-mountpoint"];
    let attach = Command::new("/usr/bin/hdiutil")
        .arg("attach")
        .args(quiet)
        .args([&disk, &image])
        .stdin(Stdio::null())
        .output();
    succeeded(attach, WHAT)?;
    let copied = app_in(&disk).and_then(|app| {
        let copy = Command::new("/usr/bin/ditto").args([&app, &new]).output();
        succeeded(copy, WHAT)
    });
    let detach = Command::new("/usr/bin/hdiutil")
        .args(["detach", "-force"])
        .arg(&disk)
        .output();
    copied.and(succeeded(detach, WHAT))?;
    let check = Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(&new)
        .output();
    succeeded(check, "The new version is damaged")
}

fn app_in(disk: &Path) -> Result<PathBuf> {
    let files = ctx(fs::read_dir(disk), "Could not open the update")?;
    let mut paths = files.flatten().map(|f| f.path());
    paths
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .ok_or_else(|| "There is no app in the update".into())
}

fn succeeded(done: std::io::Result<std::process::Output>, what: &str) -> Result<()> {
    let done = ctx(done, what)?;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    Err(format!("{what}: {}", said.trim()))
}

#[derive(Serialize, Deserialize)]
struct Job {
    place: Place,
    /// The process to wait for.
    app: u32,
}

/// How long the helper waits. Shorter in tests.
struct Limits {
    close: Duration,
    /// For the new version to show its window.
    open: Duration,
}

/// The helper: installs the new version, starts it, and goes back if it doesn't run.
pub fn finish(work: &Path) -> Result<()> {
    let limits = Limits {
        close: Duration::from_secs(60),
        open: Duration::from_secs(120),
    };
    finish_within(work, limits)
}

fn finish_within(work: &Path, limits: Limits) -> Result<()> {
    let _lock = lock(work).ok_or("An update is already under way")?;
    let job = ctx(fs::read(work.join(JOB)), "Could not read the update")?;
    let Job { place, app } = serde_json::from_slice(&job).map_err(|e| e.to_string())?;
    ctx(
        fs::write(work.join(READY), ""),
        "Could not begin the update",
    )?;
    let begun = Instant::now();
    while is_running(app) {
        if begun.elapsed() > limits.close {
            return Err("The app didn't close".into());
        }
        thread::sleep(Duration::from_millis(100));
    }
    let Err(problem) = install(&place).and_then(|()| try_out(&place, work, limits.open)) else {
        return Ok(());
    };
    let problem = match put_back(&place) {
        Ok(()) => format!("The update didn't work, so you still have the version from before. {problem}"),
        Err(e) => format!("The update didn't work, and the version from before couldn't be put back. Install the manager again from its page. {problem}. {e}"),
    };
    let _ = fs::write(work.join(PROBLEM), &problem);
    ctx(
        start(&place.program()?, NOT_UPDATED, work),
        "Could not open the app again",
    )?;
    Err(problem)
}

fn is_running(pid: u32) -> bool {
    let pid = Pid::from_u32(pid);
    let Ok(mut system) = System::new() else {
        return false;
    };
    let what = ProcessRefreshKind::nothing();
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, what);
    let found = system.process(pid);
    found.is_some_and(|p| p.status() != ProcessStatus::Zombie)
}

fn install(place: &Place) -> Result<()> {
    const WHAT: &str = "Could not replace the app";
    match place.kind {
        Kind::Windows => {
            let mut setup = Command::new(place.download());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let dir = place.target.parent().unwrap_or(Path::new(""));
                // Without a window, and leaving shortcuts as they are. The folder has to come
                // last and without quotes, even with spaces in it.
                setup.raw_arg("/S /UPDATE");
                let mut to = OsString::from("/D=");
                to.push(dir);
                setup.raw_arg(to);
            }
            let ended = ctx(setup.status(), "Could not start the installer")?;
            match ended.success() {
                true => Ok(()),
                false => Err(format!("The installer stopped ({ended})")),
            }
        }
        Kind::AppImage => ctx(fs::rename(place.download(), &place.target), WHAT),
        Kind::Mac => {
            ctx(fs::rename(&place.target, place.old()), WHAT)?;
            ctx(fs::rename(place.file("new.app"), &place.target), WHAT)
        }
    }
}

/// Starts the new version and waits until its window is up. One that takes long is left
/// alone, and so is one that was closed in the normal way.
fn try_out(place: &Place, work: &Path, limit: Duration) -> Result<()> {
    let app = start(&place.program()?, UPDATED, work);
    let mut app = ctx(app, "The new version didn't start")?;
    let begun = Instant::now();
    while !work.join(STARTED).exists() && begun.elapsed() < limit {
        match app.try_wait() {
            Ok(Some(ended)) if !ended.success() && !work.join(STARTED).exists() => {
                return Err(format!(
                    "The new version closed while it was starting ({ended})"
                ));
            }
            Ok(Some(_)) => break,
            _ => thread::sleep(Duration::from_millis(100)),
        }
    }
    Ok(())
}

fn put_back(place: &Place) -> Result<()> {
    const WHAT: &str = "Could not put the old version back";
    let old = place.old();
    match place.kind {
        // Copied, because the helper runs from it.
        Kind::Windows => {
            let mut from = ctx(fs::File::open(&old), WHAT)?;
            let copy = |to: &mut fs::File| std::io::copy(&mut from, to).map(drop);
            let copied = crate::files::replace(&place.target, copy);
            // On a full disk, which may be why the installer stopped. A program that runs can
            // still be moved.
            let put = copied.or_else(|e| fs::rename(&old, &place.target).map_err(|_| e));
            ctx(put, WHAT)
        }
        Kind::AppImage => ctx(fs::rename(old, &place.target), WHAT),
        // It never moved, if that was what failed.
        Kind::Mac if !old.exists() => Ok(()),
        Kind::Mac => {
            if place.target.exists() {
                ctx(fs::rename(&place.target, place.file("failed.app")), WHAT)?;
            }
            ctx(fs::rename(old, &place.target), WHAT)
        }
    }
}

fn start(program: &Path, how: &str, work: &Path) -> std::io::Result<Child> {
    let mut command = Command::new(program);
    // In its own group, so it isn't closed along with what started it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
        .arg(how)
        .arg(work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// How an update went, for the app that the helper started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    /// None if all went well.
    pub problem: Option<String>,
    #[serde(skip)]
    work: PathBuf,
}

impl Outcome {
    /// From what the program was started with.
    pub fn read(how: &str, work: OsString) -> Option<Outcome> {
        let work = PathBuf::from(work);
        let problem = match how {
            UPDATED => None,
            NOT_UPDATED => Some(
                fs::read_to_string(work.join(PROBLEM))
                    .unwrap_or_else(|_| "The update didn't work.".into()),
            ),
            _ => return None,
        };
        Some(Outcome { problem, work })
    }

    /// Tells the helper that the window is up.
    pub fn confirm(&self) {
        // Only where an update is under way, since anyone can start the app with these words.
        if self.work.join(JOB).is_file() {
            let _ = fs::write(self.work.join(STARTED), "");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> Asset {
        Asset {
            name: name.into(),
            size: 5,
            digest: Some(format!("sha256:{HELLO}")),
            browser_download_url: format!("{OURS}x/releases/download/v1/{name}"),
        }
    }

    const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    fn releases(text: &str) -> Vec<Release> {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn picks_the_file_for_this_kind_of_install() {
        let release = |tag: &str, draft: bool| {
            let version = &tag[1..];
            let files = [
                "windows-setup.exe",
                "mac.dmg",
                "linux.AppImage",
                "linux.deb",
            ]
            .map(|s| {
                format!(
                    r#"{{"name": "Defilade-Mod-Management-{version}-{s}", "size": 5, "digest": null,
                        "browser_download_url": "{OURS}x/{tag}/{s}"}}"#
                )
            });
            format!(
                r#"{{"tag_name": "{tag}", "draft": {draft}, "prerelease": false, "assets": [{}]}}"#,
                files.join(",")
            )
        };
        let all = [
            release("v0.6.0", false),
            release("v0.6.1", false),
            release("v0.7.0", true),
        ];
        let all = format!("[{}]", all.join(","));
        let pick = |ours: &str, suffix| {
            let ours = ours.parse().unwrap();
            super::pick(releases(&all), &ours, suffix).map(|a| a.browser_download_url)
        };
        for suffix in ["windows-setup.exe", "mac.dmg", "linux.AppImage"] {
            assert_eq!(
                pick("0.6.0", suffix),
                Ok(format!("{OURS}x/v0.6.1/{suffix}"))
            );
        }
        assert!(pick("0.6.1-test.2", "mac.dmg").is_ok());
        // Never the same version again or an older one, and never a draft.
        assert!(pick("0.6.1", "mac.dmg").is_err());
        assert!(pick("0.7.0", "mac.dmg").is_err());
        assert!(pick("0.6.0", "windows.zip").is_err());

        let elsewhere = all.replace(OURS, "https://github.com/someone-else/");
        let ours = "0.6.0".parse().unwrap();
        assert!(super::pick(releases(&elsewhere), &ours, "mac.dmg").is_err());
    }

    #[test]
    fn refuses_what_it_cannot_check() {
        let mut a = asset("x");
        assert_eq!(checksum(&a).as_deref(), Ok(HELLO));
        for digest in [
            None,
            Some(""),
            Some("sha256:"),
            Some("md5:1234"),
            Some("sha256:12"),
        ] {
            a.digest = digest.map(String::from);
            assert!(checksum(&a).is_err());
        }

        let t = tempfile::tempdir().unwrap();
        let to = t.path().join("new");
        let save = |bytes: &[u8]| save(bytes, &to, 5, HELLO, |_, _| {});
        save(b"hello").unwrap();
        for wrong in ["hellO", "hell", "hello!", ""] {
            assert!(save(wrong.as_bytes()).is_err());
            assert!(!to.exists());
        }
    }

    #[test]
    fn knows_how_it_was_installed() {
        let kind = |p: &str| Place::of_program(Path::new(p)).map(|p| (p.kind, p.target));
        let app = PathBuf::from("/Applications/Defilade Mod Management.app");
        let program = "Contents/MacOS/defilade-mod-manager";
        assert_eq!(
            kind(app.join(program).to_str().unwrap()),
            Some((Kind::Mac, app))
        );
        for elsewhere in [
            "/Volumes/Defilade Mod Management/D.app/Contents/MacOS/d",
            "/private/var/folders/x/AppTranslocation/1/d/D.app/Contents/MacOS/d",
            "/usr/bin/defilade-mod-manager",
            "/home/me/code/target/release/defilade-mod-manager",
        ] {
            assert_eq!(kind(elsewhere), None);
        }
        // The program that runs these tests isn't installed.
        assert_eq!(Place::find(), None);

        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("defilade-mod-manager.exe");
        assert_eq!(Place::of_program(&exe), None);
        fs::write(t.path().join("uninstall.exe"), "").unwrap();
        assert_eq!(Place::of_program(&exe).is_some(), cfg!(windows));
    }

    #[test]
    fn only_one_update_at_a_time() {
        let t = tempfile::tempdir().unwrap();
        let place = Place {
            kind: Kind::AppImage,
            target: t.path().join("app"),
        };
        clean(&place);
        assert!(!under_way(&place));
        let lock = begin(&place).unwrap();
        assert!(begin(&place).is_err());
        clean(&place);
        assert!(under_way(&place));
        drop(lock);
        assert!(!under_way(&place));
        clean(&place);
        assert!(!place.work().exists());
    }

    /// Small scripts play the old and the new version.
    #[cfg(unix)]
    mod with_scripts {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        const LIMITS: Limits = Limits {
            close: Duration::from_secs(20),
            open: Duration::from_secs(20),
        };

        struct Trial {
            dir: tempfile::TempDir,
            place: Place,
        }

        /// Runs an update from the old version to `new`, a script that gets `$1` and `$2`.
        fn update(new: &str) -> (Trial, Result<()>) {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("Manager.AppImage");
            fs::write(&file, "#!/bin/sh\necho \"old $1\" >> \"$2/../log\"\n").unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            let place = Place::of_image(&file).unwrap();
            let from = dir.path().join("download");
            fs::write(&from, format!("#!/bin/sh\n{new}")).unwrap();
            let download = Download::from_file(&place, &from).unwrap();
            prepare(&place).unwrap();
            drop(download);
            // Stands for the app, which closes a moment later.
            let mut app = Command::new("sleep").arg("0.3").spawn().unwrap();
            let job = Job {
                place: place.clone(),
                app: app.id(),
            };
            let json = serde_json::to_value(&job).unwrap();
            write_json(&place.file(JOB), &json, "").unwrap();
            let done = finish_within(&place.work(), LIMITS);
            app.wait().unwrap();
            (Trial { dir, place }, done)
        }

        impl Trial {
            fn runs_new(&self) -> bool {
                !fs::read_to_string(&self.place.target)
                    .unwrap()
                    .contains("old")
            }

            fn log(&self) -> String {
                let file = self.dir.path().join("log");
                let begun = Instant::now();
                while !file.exists() && begun.elapsed() < LIMITS.open {
                    thread::sleep(Duration::from_millis(20));
                }
                thread::sleep(Duration::from_millis(100));
                fs::read_to_string(file).unwrap_or_default()
            }
        }

        #[test]
        fn replaces_the_app() {
            let (t, done) =
                update("echo \"new $1\" > \"$2/../log\"; touch \"$2/started\"; sleep 1");
            done.unwrap();
            assert!(t.runs_new());
            assert_eq!(t.log(), "new --updated\n");
            // The old one stays until the new one clears it away.
            assert!(t.place.old().exists());
            clean(&t.place);
            assert!(!t.place.work().exists());
        }

        #[test]
        fn goes_back_if_the_new_version_does_not_run() {
            for broken in ["exit 3", "kill -SEGV $$"] {
                let (t, done) = update(broken);
                assert!(done
                    .unwrap_err()
                    .contains("still have the version from before"));
                assert!(!t.runs_new());
                assert_eq!(t.log(), "old --not-updated\n");
                let outcome = Outcome::read(NOT_UPDATED, t.place.work().into()).unwrap();
                assert!(outcome
                    .problem
                    .unwrap()
                    .contains("closed while it was starting"));
            }
        }

        #[test]
        fn a_window_closed_at_once_is_not_a_failure() {
            let (t, done) = update("exit 0");
            done.unwrap();
            assert!(t.runs_new());
        }

        #[test]
        fn starts_its_helper_and_only_then_lets_the_app_close() {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("Manager.AppImage");
            let run = |helper: &str| {
                fs::write(&file, format!("#!/bin/sh\n{helper}")).unwrap();
                fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
                let place = Place::of_image(&file).unwrap();
                Download::from_file(&place, &file).unwrap().hand_over(1)
            };
            run("test \"$1\" = --finish-update && touch \"$2/ready\"").unwrap();
            assert!(run("exit 1").unwrap_err().contains("nothing was changed"));
        }
    }
}
