//! Runs yt-dlp, reports its progress and lets the user cancel it.

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use serde::{Deserialize, Serialize};

const SIZES_PREFIX: &str = "SIZES ";
const PROGRESS_PREFIX: &str = "PROGRESS ";

/// Makes yt-dlp print the size of every file it will download, and then one JSON line per update.
pub const PROGRESS_ARGS: [&str; 8] = [
    "--newline",
    "--progress",
    "--progress-delta",
    "0.1",
    "--print",
    "before_dl:SIZES %(requested_formats.:.{filesize,filesize_approx})j",
    "--progress-template",
    "download:PROGRESS %(progress.{status,downloaded_bytes,total_bytes,total_bytes_estimate,speed})j",
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Downloading,
    /// Joining video and audio, or converting to MP3.
    Processing,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    pub phase: Phase,
    /// 0 to 100 for the whole download, or `None` when yt-dlp does not know the size.
    pub percent: Option<f64>,
    /// Bytes per second.
    pub speed: Option<f64>,
    /// Seconds left.
    pub eta: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Completed,
    Cancelled,
}

#[derive(Deserialize)]
struct FileSize {
    filesize: Option<f64>,
    filesize_approx: Option<f64>,
}

#[derive(Deserialize)]
struct Update {
    status: String,
    downloaded_bytes: Option<f64>,
    total_bytes: Option<f64>,
    total_bytes_estimate: Option<f64>,
    speed: Option<f64>,
}

/// Turns the output of yt-dlp into a single percentage. An MP4 is usually two downloads (video and
/// audio), and yt-dlp counts each one from 0 to 100.
#[derive(Default)]
struct ProgressTracker {
    sizes: Vec<Option<f64>>,
    finished_files: usize,
    percent: f64,
}

impl ProgressTracker {
    fn read_line(&mut self, line: &str) -> Option<Progress> {
        if let Some(json) = line.strip_prefix(SIZES_PREFIX) {
            let files: Vec<FileSize> = serde_json::from_str(json).unwrap_or_default();
            self.sizes = files
                .iter()
                .map(|file| file.filesize.or(file.filesize_approx).filter(|s| *s > 0.0))
                .collect();
            return None;
        }

        let update: Update = serde_json::from_str(line.strip_prefix(PROGRESS_PREFIX)?).ok()?;
        match update.status.as_str() {
            "downloading" => Some(self.downloading(&update)),
            "finished" => self.file_finished(),
            _ => None,
        }
    }

    fn file_count(&self) -> usize {
        self.sizes.len().max(1)
    }

    fn file_finished(&mut self) -> Option<Progress> {
        self.finished_files += 1;
        if self.finished_files < self.file_count() {
            return None;
        }
        Some(Progress {
            phase: Phase::Processing,
            percent: Some(100.0),
            speed: None,
            eta: None,
        })
    }

    fn downloading(&mut self, update: &Update) -> Progress {
        let speed = update.speed.filter(|s| *s > 0.0);
        let mut progress = Progress {
            phase: Phase::Downloading,
            percent: None,
            speed,
            eta: None,
        };

        let total = update.total_bytes.or(update.total_bytes_estimate);
        let (Some(total), Some(downloaded)) = (total.filter(|t| *t > 0.0), update.downloaded_bytes)
        else {
            return progress;
        };

        let current = self.finished_files.min(self.file_count() - 1);
        let fraction = (downloaded / total).clamp(0.0, 1.0);
        let known_sizes: Option<Vec<f64>> = self.sizes.iter().copied().collect();

        let (overall, bytes_left) = match known_sizes {
            Some(sizes) if !sizes.is_empty() => {
                let whole: f64 = sizes.iter().sum();
                let done = sizes[..current].iter().sum::<f64>() + sizes[current] * fraction;
                (done / whole, Some(whole - done))
            }
            // Without every size, count each file as an equal part.
            _ => {
                let files = self.file_count();
                let left = (files == 1).then_some(total - downloaded);
                ((current as f64 + fraction) / files as f64, left)
            }
        };

        // Estimated sizes change while downloading; never move the bar backwards.
        self.percent = self.percent.max(overall * 100.0);
        progress.percent = Some(self.percent);
        progress.eta = bytes_left
            .zip(speed)
            .map(|(left, speed)| left.max(0.0) / speed);
        progress
    }
}

#[derive(Default)]
struct Active {
    pid: Option<u32>,
    cancelled: bool,
}

/// Holds the download in progress. There is at most one.
#[derive(Default)]
pub struct Downloads(Mutex<Option<Active>>);

impl Downloads {
    fn lock(&self) -> MutexGuard<'_, Option<Active>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reserves the slot. It is released when the returned value is dropped.
    pub fn begin(&self) -> Result<ActiveDownload<'_>, String> {
        let mut active = self.lock();
        if active.is_some() {
            return Err("Another download is already running".to_string());
        }
        *active = Some(Active::default());
        Ok(ActiveDownload(self))
    }

    pub fn cancel(&self) {
        if let Some(active) = self.lock().as_mut() {
            active.cancelled = true;
            if let Some(pid) = active.pid {
                kill_tree(pid);
            }
        }
    }

    /// Cancels and waits until the download has deleted its unfinished files.
    pub fn cancel_and_wait(&self, timeout: Duration) {
        self.cancel();
        let start = Instant::now();
        while self.lock().is_some() && start.elapsed() < timeout {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

pub struct ActiveDownload<'a>(&'a Downloads);

impl Drop for ActiveDownload<'_> {
    fn drop(&mut self) {
        *self.0.lock() = None;
    }
}

impl ActiveDownload<'_> {
    pub fn is_cancelled(&self) -> bool {
        self.0.lock().as_ref().is_some_and(|a| a.cancelled)
    }

    /// Runs the command until it ends or is cancelled. Blocks the current thread.
    pub fn run(
        &self,
        command: &mut Command,
        mut on_progress: impl FnMut(Progress),
    ) -> Result<Outcome, String> {
        if self.is_cancelled() {
            return Ok(Outcome::Cancelled);
        }

        #[cfg(not(windows))]
        std::os::unix::process::CommandExt::process_group(command, 0);

        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Error while executing yt-dlp: {}", e))?;

        if let Some(active) = self.0.lock().as_mut() {
            active.pid = Some(child.id());
            // Cancelled while the process was starting.
            if active.cancelled {
                kill_tree(child.id());
            }
        }

        // Read stderr on its own thread: if its pipe filled up, yt-dlp would stop.
        let stderr = child.stderr.take();
        let stderr_reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut stderr) = stderr {
                let _ = stderr.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).trim().to_string()
        });

        let mut tracker = ProgressTracker::default();
        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).split(b'\n').map_while(Result::ok) {
                if let Some(progress) = tracker.read_line(String::from_utf8_lossy(&line).trim()) {
                    on_progress(progress);
                }
            }
        }

        let status = child
            .wait()
            .map_err(|e| format!("Error while executing yt-dlp: {}", e))?;
        let stderr = stderr_reader.join().unwrap_or_default();

        if status.success() {
            Ok(Outcome::Completed)
        } else if self.is_cancelled() {
            Ok(Outcome::Cancelled)
        } else if stderr.is_empty() {
            Err(format!("yt-dlp exited with {} and no output", status))
        } else {
            Err(format!("Error in yt-dlp: {}", stderr))
        }
    }
}

/// yt-dlp.exe starts a second yt-dlp, which starts ffmpeg and deno, so killing only the process we
/// launched would leave the download running.
#[cfg(windows)]
fn kill_tree(pid: u32) {
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(crate::CREATE_NO_WINDOW)
        .output();
}

#[cfg(not(windows))]
fn kill_tree(pid: u32) {
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{}", pid)])
        .output();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn percent(tracker: &mut ProgressTracker, line: &str) -> Option<f64> {
        tracker.read_line(line).and_then(|p| p.percent)
    }

    #[test]
    fn joins_video_and_audio_into_one_percentage() {
        let mut tracker = ProgressTracker::default();
        let sizes =
            r#"SIZES [{"filesize": 900, "filesize_approx": 899}, {"filesize_approx": 100}]"#;
        assert_eq!(tracker.read_line(sizes), None);

        let video = tracker
            .read_line(r#"PROGRESS {"status": "downloading", "downloaded_bytes": 450, "total_bytes": 900, "speed": 55}"#)
            .unwrap();
        assert_eq!(video.phase, Phase::Downloading);
        assert_eq!(video.percent, Some(45.0));
        assert_eq!(video.eta, Some(10.0));

        assert_eq!(
            tracker.read_line(r#"PROGRESS {"status": "finished"}"#),
            None
        );
        let audio =
            r#"PROGRESS {"status": "downloading", "downloaded_bytes": 50, "total_bytes": 100}"#;
        assert_eq!(percent(&mut tracker, audio), Some(95.0));

        let end = tracker
            .read_line(r#"PROGRESS {"status": "finished"}"#)
            .unwrap();
        assert_eq!(end.phase, Phase::Processing);
        assert_eq!(end.percent, Some(100.0));
    }

    #[test]
    fn single_file_never_goes_backwards() {
        let mut tracker = ProgressTracker::default();
        tracker.read_line("SIZES []");
        let half = r#"PROGRESS {"status": "downloading", "downloaded_bytes": 50, "total_bytes_estimate": 100}"#;
        let bigger = r#"PROGRESS {"status": "downloading", "downloaded_bytes": 60, "total_bytes_estimate": 200}"#;
        assert_eq!(percent(&mut tracker, half), Some(50.0));
        assert_eq!(percent(&mut tracker, bigger), Some(50.0));
    }

    #[test]
    fn unknown_size_has_no_percentage() {
        let mut tracker = ProgressTracker::default();
        let line = r#"PROGRESS {"status": "downloading", "downloaded_bytes": 50, "speed": null}"#;
        let progress = tracker.read_line(line).unwrap();
        assert_eq!(progress.percent, None);
        assert_eq!(progress.speed, None);
    }

    #[test]
    fn ignores_other_output() {
        let mut tracker = ProgressTracker::default();
        assert_eq!(tracker.read_line("[youtube] Extracting URL"), None);
        assert_eq!(tracker.read_line("PROGRESS not json"), None);
        assert_eq!(tracker.read_line(""), None);
    }

    #[test]
    fn allows_one_download_at_a_time() {
        let downloads = Downloads::default();
        let first = downloads.begin().unwrap();
        assert!(downloads.begin().is_err());
        drop(first);
        assert!(downloads.begin().is_ok());
    }

    #[test]
    fn cancelling_before_the_start_skips_the_command() {
        let downloads = Downloads::default();
        let active = downloads.begin().unwrap();
        downloads.cancel();
        let result = active.run(&mut Command::new("does-not-exist"), |_| {});
        assert_eq!(result, Ok(Outcome::Cancelled));
    }

    #[test]
    fn closing_waits_for_the_download_to_clean_up() {
        let downloads = Downloads::default();
        let start = Instant::now();
        downloads.cancel_and_wait(Duration::from_secs(5));
        assert!(start.elapsed() < Duration::from_secs(1));

        std::thread::scope(|scope| {
            let active = downloads.begin().unwrap();
            scope.spawn(move || {
                while !active.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(10));
                }
                std::thread::sleep(Duration::from_millis(300));
            });
            downloads.cancel_and_wait(Duration::from_secs(5));
            assert!(downloads.begin().is_ok());
        });
    }

    #[cfg(windows)]
    #[test]
    fn cancelling_stops_child_processes() {
        let downloads = Downloads::default();
        let active = downloads.begin().unwrap();
        let start = std::time::Instant::now();

        // cmd starts ping, which keeps the output open for 30 seconds unless it is killed too.
        let mut command = Command::new("cmd");
        command.args(["/C", "ping -n 30 127.0.0.1"]);

        let result = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(1));
                downloads.cancel();
            });
            active.run(&mut command, |_| {})
        });

        assert_eq!(result, Ok(Outcome::Cancelled));
        assert!(start.elapsed().as_secs() < 15);
    }
}
