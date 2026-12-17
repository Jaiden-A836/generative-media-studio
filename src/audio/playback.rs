//! Preview playback through the system audio player.
//!
//! The mix is written to a temporary WAV and handed to `afplay`, `aplay` or
//! `paplay`. Dropping a [`Player`] stops playback and deletes the file.

use std::io;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::Stereo;
use super::export::wav_bytes;

const PLAYERS: [&str; 3] = ["afplay", "aplay", "paplay"];

/// Finds the first available system audio player.
pub fn find_player() -> Option<&'static str> {
    PLAYERS.into_iter().find(|name| {
        Command::new(name)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    })
}

/// A running preview.
pub struct Player {
    child: Child,
    temp: PathBuf,
    started: Instant,
    length: Duration,
    /// Name of the system player in use.
    pub backend: &'static str,
}

impl Player {
    /// Starts playing `audio` in the background.
    pub fn start(audio: &Stereo, sample_rate: u32, sampwidth: u32) -> io::Result<Self> {
        let backend = find_player().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "no audio player found (tried afplay, aplay, paplay)",
            )
        })?;
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let temp = std::env::temp_dir().join(format!(
            "vespera_preview_{}_{}.wav",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&temp, wav_bytes(audio, sample_rate, sampwidth))?;
        let mut command = Command::new(backend);
        command
            .arg(&temp)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let child = match command.spawn() {
            Ok(child) => child,
            Err(err) => {
                let _ = std::fs::remove_file(&temp);
                return Err(err);
            }
        };
        Ok(Self {
            child,
            temp,
            started: Instant::now(),
            length: Duration::from_secs_f64(audio.len() as f64 / f64::from(sample_rate)),
            backend,
        })
    }

    /// Seconds since playback began, capped at the clip length.
    pub fn position(&self) -> f64 {
        self.started.elapsed().min(self.length).as_secs_f64()
    }

    /// True while the player process is still running.
    pub fn is_playing(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Stops playback and removes the temporary file.
    pub fn stop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            #[cfg(unix)]
            {
                // The child leads its own process group; a negative pid
                // signals the whole group so helper processes die too.
                let _ = Command::new("kill")
                    .args(["-KILL", &format!("-{}", self.child.id())])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        let _ = std::fs::remove_file(&self.temp);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}
