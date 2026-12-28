//! Keeps yt-dlp up to date. YouTube changes often and old versions stop working, so the yt-dlp
//! bundled with the app is only the starting point: newer ones are kept in the app data folder.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// After a successful check, wait this long before asking again.
const CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);

const UPDATE_ARGS: [&str; 2] = ["--ignore-config", "-U"];
const VERSION_ARGS: [&str; 2] = ["--ignore-config", "--version"];

#[derive(Default)]
pub struct Updater {
    /// How many times yt-dlp has been replaced. Locked for reading while yt-dlp is downloading, so
    /// it is never replaced halfway through.
    replacements: RwLock<u64>,
    /// Last successful check. Locked during a check, so there is only one at a time.
    last_check: Mutex<Option<Instant>>,
}

impl Updater {
    /// Keeps yt-dlp from being replaced until the returned value is dropped.
    pub fn hold(&self) -> RwLockReadGuard<'_, u64> {
        self.replacements.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Looks for a newer yt-dlp and installs it in `dir`. Blocks until it ends, and waits for the
    /// download in progress before replacing yt-dlp.
    pub fn update(&self, bundled: &Path, dir: &Path) -> Result<(), String> {
        self.update_with(bundled, dir, run_yt_dlp)
    }

    fn update_with(
        &self,
        bundled: &Path,
        dir: &Path,
        run: impl Fn(&Path, &[&str]) -> bool,
    ) -> Result<(), String> {
        let mut last_check = self.last_check.lock().unwrap_or_else(|e| e.into_inner());
        if last_check.is_some_and(|time| time.elapsed() < CHECK_INTERVAL) {
            return Ok(());
        }

        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Could not create the yt-dlp folder: {}", e))?;

        // yt-dlp updates its own file, so let it work on a copy that nobody is using.
        let candidate = dir.join("yt-dlp.new.exe");
        let result = self.install_newer(bundled, dir, &candidate, run);
        let _ = std::fs::remove_file(&candidate);

        if result.is_ok() {
            *last_check = Some(Instant::now());
        }
        result
    }

    fn install_newer(
        &self,
        bundled: &Path,
        dir: &Path,
        candidate: &Path,
        run: impl Fn(&Path, &[&str]) -> bool,
    ) -> Result<(), String> {
        let current = current_path(bundled, dir);
        std::fs::copy(&current, candidate).map_err(|e| format!("Could not copy yt-dlp: {}", e))?;

        let updated = run(candidate, &UPDATE_ARGS);
        if updated && same_contents(&current, candidate)? {
            return Ok(());
        }

        let works = run(candidate, &VERSION_ARGS);
        if updated && works {
            return self.replace(|| std::fs::rename(candidate, installed_path(dir)));
        }
        if !works && current != bundled {
            // The installed copy is damaged: go back to the bundled one.
            self.replace(|| std::fs::remove_file(&current))?;
        }
        Err("yt-dlp could not update itself".to_string())
    }

    /// Windows can keep the file locked for a moment after yt-dlp ends, so it tries a few times.
    fn replace(&self, change: impl Fn() -> std::io::Result<()>) -> Result<(), String> {
        let mut replacements = self.replacements.write().unwrap_or_else(|e| e.into_inner());
        let mut result = change();
        for _ in 0..10 {
            if result.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
            result = change();
        }
        result.map_err(|e| format!("Could not replace yt-dlp: {}", e))?;
        *replacements += 1;
        Ok(())
    }
}

fn installed_path(dir: &Path) -> PathBuf {
    dir.join("yt-dlp.exe")
}

/// The updated yt-dlp, or the bundled one if it has never been updated.
pub fn current_path(bundled: &Path, dir: &Path) -> PathBuf {
    let installed = installed_path(dir);
    if installed.exists() {
        installed
    } else {
        bundled.to_path_buf()
    }
}

fn same_contents(a: &Path, b: &Path) -> Result<bool, String> {
    let read = |path| std::fs::read(path).map_err(|e| format!("Could not read yt-dlp: {}", e));
    Ok(read(a)? == read(b)?)
}

fn run_yt_dlp(path: &Path, args: &[&str]) -> bool {
    let mut command = Command::new(path);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(crate::CREATE_NO_WINDOW);
    command.status().is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A folder with a bundled yt-dlp ("v1"), deleted at the end of the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("videodownloader-test-{}-{}", std::process::id(), name);
            let path = std::env::temp_dir().join(name);
            std::fs::create_dir_all(path.join("data")).unwrap();
            std::fs::write(path.join("bundled.exe"), "v1").unwrap();
            Self(path)
        }

        fn bundled(&self) -> PathBuf {
            self.0.join("bundled.exe")
        }

        fn data(&self) -> PathBuf {
            self.0.join("data")
        }

        fn current(&self) -> String {
            std::fs::read_to_string(current_path(&self.bundled(), &self.data())).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn updates_to(version: &'static str) -> impl Fn(&Path, &[&str]) -> bool {
        move |path, args| args != UPDATE_ARGS || std::fs::write(path, version).is_ok()
    }

    #[test]
    fn installs_a_newer_version() {
        let folder = Folder::new("newer");
        let updater = Updater::default();
        let result = updater.update_with(&folder.bundled(), &folder.data(), updates_to("v2"));

        assert_eq!(result, Ok(()));
        assert_eq!(folder.current(), "v2");
        assert_eq!(*updater.hold(), 1);
        assert_eq!(std::fs::read_to_string(folder.bundled()).unwrap(), "v1");
        assert!(!folder.data().join("yt-dlp.new.exe").exists());
    }

    #[test]
    fn keeps_the_bundled_one_when_it_is_the_latest() {
        let folder = Folder::new("latest");
        let updater = Updater::default();
        let result = updater.update_with(&folder.bundled(), &folder.data(), updates_to("v1"));

        assert_eq!(result, Ok(()));
        assert_eq!(*updater.hold(), 0);
        assert!(!installed_path(&folder.data()).exists());
    }

    #[test]
    fn asks_again_only_after_a_failed_check() {
        let folder = Folder::new("interval");
        let updater = Updater::default();
        let checks = Cell::new(0);
        let check = |online: bool| {
            updater.update_with(&folder.bundled(), &folder.data(), |_, args| {
                if args == UPDATE_ARGS {
                    checks.set(checks.get() + 1);
                    return online;
                }
                true
            })
        };

        assert!(check(false).is_err());
        assert!(check(true).is_ok());
        assert!(check(true).is_ok());
        assert_eq!(checks.get(), 2);
    }

    #[test]
    fn does_not_install_a_version_that_does_not_start() {
        let folder = Folder::new("broken-update");
        let updater = Updater::default();
        let result = updater.update_with(&folder.bundled(), &folder.data(), |path, args| {
            args == UPDATE_ARGS && std::fs::write(path, "broken").is_ok()
        });

        assert!(result.is_err());
        assert_eq!(folder.current(), "v1");
    }

    #[test]
    fn failing_to_update_keeps_the_installed_version() {
        let folder = Folder::new("offline");
        std::fs::write(installed_path(&folder.data()), "v2").unwrap();
        let updater = Updater::default();
        let result = updater.update_with(&folder.bundled(), &folder.data(), |_, args| {
            args != UPDATE_ARGS
        });

        assert!(result.is_err());
        assert_eq!(folder.current(), "v2");
    }

    #[test]
    fn goes_back_to_the_bundled_one_if_the_installed_one_is_damaged() {
        let folder = Folder::new("damaged");
        std::fs::write(installed_path(&folder.data()), "damaged").unwrap();
        let updater = Updater::default();
        let result = updater.update_with(&folder.bundled(), &folder.data(), |_, _| false);

        assert!(result.is_err());
        assert_eq!(folder.current(), "v1");
        assert_eq!(*updater.hold(), 1);
    }

    #[test]
    fn waits_for_the_download_before_replacing() {
        let folder = Folder::new("busy");
        let updater = Updater::default();

        std::thread::scope(|scope| {
            let download = updater.hold();
            let update = scope
                .spawn(|| updater.update_with(&folder.bundled(), &folder.data(), updates_to("v2")));
            std::thread::sleep(Duration::from_millis(300));
            assert!(!update.is_finished());
            assert_eq!(folder.current(), "v1");

            drop(download);
            assert_eq!(update.join().unwrap(), Ok(()));
            assert_eq!(folder.current(), "v2");
        });
    }
}
