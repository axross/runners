//! where Marshal runs from on macOS: it starts and controls an agent only from a bundle
//! directly inside `/Applications` or `~/Applications`. The rule reads the app's own
//! path alone, so a translocated copy, which runs from a random folder, is refused with
//! no translocation check, for which Apple offers no supported way.

use std::path::Path;

/// the variable that lets a debug build run from anywhere, for the tests; a release
/// build ignores it.
pub const ANY_LOCATION_VARIABLE: &str = "MARSHAL_TEST_ANY_LOCATION";

/// the licence notices' place inside a bundle.
const NOTICES: &str = "Contents/Resources/THIRD-PARTY-NOTICES.txt";

/// the bundle that the executable at `executable` runs from, `<name>.app` in
/// `<name>.app/Contents/MacOS/<file>`, or `None` when it is not at that path.
#[must_use]
pub fn bundle_of(executable: &Path) -> Option<&Path> {
    let mut up = executable.ancestors().skip(1);
    let (macos, contents, bundle) = (up.next()?, up.next()?, up.next()?);
    let named = |path: &Path, name: &str| path.file_name().is_some_and(|found| found == name);
    let is_bundle = bundle
        .extension()
        .is_some_and(|extension| extension == "app");
    (named(macos, "MacOS") && named(contents, "Contents") && is_bundle).then_some(bundle)
}

/// whether the executable at `executable` is the one of a bundle directly inside
/// `/Applications` or `home`'s `Applications`: `<folder>/<name>.app/Contents/MacOS/<file>`.
#[must_use]
pub fn in_applications(executable: &Path, home: Option<&Path>) -> bool {
    let Some(folder) = bundle_of(executable).and_then(Path::parent) else {
        return false;
    };
    folder == Path::new("/Applications")
        || home.is_some_and(|home| folder == home.join("Applications"))
}

/// where the licence notices are in the bundle that the executable at `executable` runs
/// from, as the window writes it: the full path for a copy in `/Applications` and one
/// starting `~/` for a copy in `home`'s `Applications`. `None` for any other place, where
/// the window names the notices of a copy in `/Applications`.
#[must_use]
pub fn notices_path(executable: &Path, home: Option<&Path>) -> Option<String> {
    if !in_applications(executable, home) {
        return None;
    }
    let bundle = bundle_of(executable)?;
    Some(match home.and_then(|home| bundle.strip_prefix(home).ok()) {
        Some(inside) => format!("~/{}/{NOTICES}", inside.display()),
        None => format!("{}/{NOTICES}", bundle.display()),
    })
}

/// whether this process may start and control an agent: always off macOS, and on macOS
/// only from Applications, or in a debug build that a test lets run anywhere.
#[must_use]
pub fn may_control_agent(executable: &Path) -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    if cfg!(debug_assertions) && std::env::var_os(ANY_LOCATION_VARIABLE).is_some() {
        return true;
    }
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    in_applications(executable, home.as_deref())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{bundle_of, in_applications, notices_path};

    #[test]
    fn the_profile_is_the_one_ci_asked_for() {
        let debug_profile = cfg!(debug_assertions);
        match std::env::var("MARSHAL_EXPECT_RELEASE").as_deref() {
            Ok("1") => assert!(!debug_profile, "this test was built in the debug profile"),
            Ok("0") => assert!(debug_profile, "this test was built in the release profile"),
            _ => {}
        }
    }

    #[cfg(all(target_os = "macos", not(debug_assertions)))]
    #[test]
    fn a_release_build_ignores_the_variable() {
        use super::{ANY_LOCATION_VARIABLE, may_control_agent};

        // CI's release step sets it, so the test fails if a release build reads it
        if std::env::var("MARSHAL_EXPECT_RELEASE").as_deref() == Ok("1") {
            assert!(
                std::env::var_os(ANY_LOCATION_VARIABLE).is_some(),
                "the release step sets {ANY_LOCATION_VARIABLE}"
            );
        }
        let downloads = Path::new("/Users/someone/Downloads/Marshal.app/Contents/MacOS/m");
        assert!(!may_control_agent(downloads));
    }

    const HOME: &str = "/Users/someone";

    fn allowed(path: &str) -> bool {
        in_applications(Path::new(path), Some(Path::new(HOME)))
    }

    #[test]
    fn a_bundle_directly_in_either_applications_folder_is_allowed() {
        assert!(allowed(
            "/Applications/Marshal.app/Contents/MacOS/marshal-app"
        ));
        assert!(allowed(
            "/Users/someone/Applications/Marshal.app/Contents/MacOS/marshal-app"
        ));
    }

    #[test]
    fn every_other_place_is_refused() {
        for path in [
            // the mounted disk image
            "/Volumes/Marshal/Marshal.app/Contents/MacOS/marshal-app",
            // a translocated copy
            "/private/var/folders/x/T/AppTranslocation/ABCD/d/Marshal.app/Contents/MacOS/marshal-app",
            "/Users/someone/Downloads/Marshal.app/Contents/MacOS/marshal-app",
            // a subfolder of Applications
            "/Applications/Tools/Marshal.app/Contents/MacOS/marshal-app",
            // another user's Applications
            "/Users/other/Applications/Marshal.app/Contents/MacOS/marshal-app",
            // not a bundle's executable
            "/Applications/marshal-app",
            "/Applications/Marshal/Contents/MacOS/marshal-app",
            "/Applications/Marshal.app/Contents/Resources/marshal-app",
            "/Applications/Marshal.app/marshal-app",
        ] {
            assert!(!allowed(path), "{path}");
        }
    }

    #[test]
    fn without_a_home_only_the_system_folder_is_allowed() {
        let user = Path::new("/Users/someone/Applications/Marshal.app/Contents/MacOS/m");
        assert!(!in_applications(user, None));
        let system = Path::new("/Applications/Marshal.app/Contents/MacOS/m");
        assert!(in_applications(system, None));
    }

    #[test]
    fn the_bundle_is_the_app_directory_three_levels_above_the_executable() {
        assert_eq!(
            bundle_of(Path::new(
                "/Applications/Marshal.app/Contents/MacOS/marshal-app"
            )),
            Some(Path::new("/Applications/Marshal.app"))
        );
    }

    #[test]
    fn a_path_that_only_has_an_app_folder_three_levels_up_is_not_a_bundle_executable() {
        for path in [
            "/tmp/target/debug/marshal-app",
            "/Applications/Marshal.app/Resources/helpers/marshal-app",
            "/Applications/Marshal.app/Contents/Helpers/marshal-app",
            "/Applications/Marshal.app/Other/MacOS/marshal-app",
            "/Applications/Marshal/Contents/MacOS/marshal-app",
            "marshal-app",
        ] {
            assert_eq!(bundle_of(Path::new(path)), None, "{path}");
        }
    }

    #[test]
    fn the_notices_are_in_the_running_bundle_as_each_applications_folder_writes_it() {
        let home = Some(Path::new(HOME));
        for (executable, shown) in [
            (
                "/Applications/Marshal.app/Contents/MacOS/marshal-app",
                "/Applications/Marshal.app/Contents/Resources/THIRD-PARTY-NOTICES.txt",
            ),
            (
                "/Users/someone/Applications/Marshal.app/Contents/MacOS/marshal-app",
                "~/Applications/Marshal.app/Contents/Resources/THIRD-PARTY-NOTICES.txt",
            ),
        ] {
            assert_eq!(
                notices_path(Path::new(executable), home).as_deref(),
                Some(shown)
            );
        }
        // the system folder needs no home, and a user folder needs one
        assert!(
            notices_path(
                Path::new("/Applications/Marshal.app/Contents/MacOS/m"),
                None
            )
            .is_some()
        );
        assert_eq!(
            notices_path(
                Path::new("/Users/someone/Applications/Marshal.app/Contents/MacOS/m"),
                None
            ),
            None
        );
    }

    #[test]
    fn outside_a_bundle_in_applications_there_is_no_path_of_its_own() {
        let home = Some(Path::new(HOME));
        for executable in [
            "/Users/someone/dev/target/debug/marshal-app",
            "/Volumes/Marshal/Marshal.app/Contents/MacOS/marshal-app",
            "/Applications/Marshal.app/Contents/Resources/marshal-app",
            "C:\\Users\\someone\\AppData\\Local\\Programs\\marshal\\marshal-app.exe",
        ] {
            assert_eq!(
                notices_path(Path::new(executable), home),
                None,
                "{executable}"
            );
        }
    }
}
