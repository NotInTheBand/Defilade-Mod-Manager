//! What macOS code signing asks of a loader. Away from a Mac there is nothing to do.

use crate::{ctx, Result};
use std::path::Path;
use std::process::{Command, Output};

const CODESIGN: &str = "/usr/bin/codesign";

fn run(program: &str, args: &[&str], file: &Path) -> std::io::Result<Output> {
    Command::new(program).args(args).arg(file).output()
}

/// Clears the "downloaded from the internet" mark, and signs the loader for this computer if
/// it has no valid signature. Apple Silicon loads nothing that is unsigned.
pub(crate) fn make_loadable(loader: &Path) -> Result<()> {
    if !cfg!(target_os = "macos") {
        return Ok(());
    }
    // Fails when there is no mark, which is fine.
    let _ = run("/usr/bin/xattr", &["-d", "com.apple.quarantine"], loader);
    let what = "Could not sign DefiladeSE for this Mac";
    if ctx(run(CODESIGN, &["--verify"], loader), what)?
        .status
        .success()
    {
        return Ok(());
    }
    let signed = ctx(run(CODESIGN, &["--force", "--sign", "-"], loader), what)?;
    if signed.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&signed.stderr);
    Err(format!("{what}: {}", why.trim()))
}

/// True if the app is signed so that macOS only lets it load its own developer's libraries.
pub(crate) fn refuses_loaders(app: &Path) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let args = ["--display", "--verbose=2", "--entitlements", ":-"];
    run(CODESIGN, &args, app).is_ok_and(|o| {
        o.status.success()
            && is_locked(
                &String::from_utf8_lossy(&o.stderr),
                &String::from_utf8_lossy(&o.stdout),
            )
    })
}

/// `details` has a line like `CodeDirectory v=20500 size=9 flags=0x10000(runtime) hashes=9`.
fn is_locked(details: &str, entitlements: &str) -> bool {
    let strict = details
        .lines()
        .filter(|l| l.starts_with("CodeDirectory "))
        .filter_map(|l| l.split_once("flags=")?.1.split_whitespace().next())
        .any(|f| f.contains("runtime") || f.contains("library-validation"));
    let exempt = entitlements
        .split_once("<key>com.apple.security.cs.disable-library-validation</key>")
        .is_some_and(|(_, value)| value.trim_start().starts_with("<true/>"));
    strict && !exempt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_signing_details() {
        let runtime = "Identifier=x\nCodeDirectory v=20500 size=9 flags=0x10000(runtime) hashes=9";
        let adhoc = "Identifier=x\nCodeDirectory v=20400 size=9 flags=0x2(adhoc) hashes=9";
        let key = "<key>com.apple.security.cs.disable-library-validation</key>";
        assert!(is_locked(runtime, ""));
        assert!(is_locked(runtime, &format!("{key}\n<false/>")));
        assert!(!is_locked(runtime, &format!("{key}\n\t<true/>")));
        assert!(!is_locked(adhoc, ""));
    }

    /// Uses real libraries and a real app, with Apple's own compiler and signing tool.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_real_app_loads_the_loader_and_gets_its_signature_back() {
        use crate::{extender, game::Build, mods::tests::mac_game, session};
        use std::fs;

        fn sh(dir: &Path, script: &str) -> Output {
            Command::new("/bin/sh")
                .args(["-ec", script])
                .current_dir(dir)
                .output()
                .unwrap()
        }
        fn ok(dir: &Path, script: &str) {
            let o = sh(dir, script);
            assert!(o.status.success(), "{script}\n{o:?}");
        }

        let t = tempfile::tempdir().unwrap();
        let g = mac_game(t.path());
        ok(
            t.path(),
            r#"
            lib=libsentry.macos.release.dylib
            echo 'const char *who(void) { return "game"; }' > game.c
            echo 'const char *who(void) { return "DefiladeSE"; }
                  const char *next = "libsentry_orig.macos.release.dylib";' > loader.c
            cat > main.c <<'END'
            #include <dlfcn.h>
            #include <stdio.h>
            int main(int argc, char **argv) {
                void *lib = dlopen(argv[1], RTLD_NOW);
                if (!lib) { puts(dlerror()); return 1; }
                puts(((const char *(*)(void))dlsym(lib, "who"))());
                return 0;
            }
END
            app=Defilade.app/Contents
            mkdir -p $app/MacOS user/mods/DefiladeSE
            cat > $app/Info.plist <<'END'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Defilade</string>
<key>CFBundleIdentifier</key><string>test.defilade</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
END
            cc main.c -o $app/MacOS/Defilade
            cc -dynamiclib game.c -o $app/Frameworks/$lib
            cc -dynamiclib loader.c -o $lib
            codesign --remove-signature $lib
            xattr -w com.apple.quarantine '0081;0;Safari;' $lib
            codesign --force --deep --sign - Defilade.app
            codesign --verify --deep --strict Defilade.app
            "#,
        );
        let who = || {
            let run =
                "cd Defilade.app/Contents; MacOS/Defilade Frameworks/libsentry.macos.release.dylib";
            String::from_utf8(sh(t.path(), run).stdout).unwrap()
        };
        assert_eq!(who(), "game\n");
        assert_eq!(g.build, Build::Mac);

        let loader = t.path().join(extender::MAC_DYLIB);
        let from = t.path().join("from");
        fs::create_dir(&from).unwrap();
        extender::install(&g, &loader, &from, 1).unwrap();
        assert_eq!(who(), "game\n");
        session::play(
            &g,
            true,
            || Ok(()),
            || {
                assert_eq!(who(), "DefiladeSE\n");
                Ok(())
            },
        )
        .unwrap();
        extender::disarm(&g, false).unwrap();
        assert_eq!(who(), "game\n");
        ok(
            t.path(),
            "codesign --verify --deep --strict Defilade.app; ! xattr user/mods/DefiladeSE/dmm-loader.dll | grep quarantine",
        );

        // Signed the strict way, the game has to be left alone.
        assert!(!refuses_loaders(&t.path().join("Defilade.app")));
        ok(
            t.path(),
            "codesign --force --options runtime --sign - Defilade.app",
        );
        assert!(refuses_loaders(&t.path().join("Defilade.app")));
        assert!(extender::arm(&g).is_err());
        assert_eq!(who(), "game\n");
    }
}
