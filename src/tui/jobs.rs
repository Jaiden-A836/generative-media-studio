//! Background work for the UI: one worker thread per job, polled each tick.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Instant;

/// Shared progress counters a worker can update.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
}

impl Progress {
    /// Records progress.
    pub fn set(&self, done: usize, total: usize) {
        self.total.store(total, Ordering::Relaxed);
        self.done.store(done, Ordering::Relaxed);
    }

    /// Completed fraction in `[0, 1]`, or `None` before any report.
    pub fn ratio(&self) -> Option<f64> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0)
            .then(|| (self.done.load(Ordering::Relaxed) as f64 / total as f64).clamp(0.0, 1.0))
    }
}

/// A running background task producing `T`.
pub struct Job<T> {
    rx: Receiver<Result<T, String>>,
    pub label: &'static str,
    pub progress: Arc<Progress>,
    started: Instant,
}

impl<T: Send + 'static> Job<T> {
    /// Runs `work` on a new thread. The closure receives the job's progress
    /// counters.
    pub fn spawn(
        label: &'static str,
        work: impl FnOnce(&Progress) -> anyhow::Result<T> + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let progress = Arc::new(Progress::default());
        let worker_progress = Arc::clone(&progress);
        thread::spawn(move || {
            let result = work(&worker_progress).map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
        });
        Self {
            rx,
            label,
            progress,
            started: Instant::now(),
        }
    }

    /// Seconds since the job started.
    pub fn elapsed(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// Returns the result once the worker has finished.
    pub fn poll(&self) -> Option<Result<T, String>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("worker stopped unexpectedly".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn wait<T: Send + 'static>(job: &Job<T>) -> Result<T, String> {
        for _ in 0..200 {
            if let Some(result) = job.poll() {
                return result;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("job did not finish");
    }

    #[test]
    fn returns_the_value() {
        let job = Job::spawn("t", |p| {
            p.set(1, 2);
            Ok(41 + 1)
        });
        assert_eq!(wait(&job), Ok(42));
        assert_eq!(job.progress.ratio(), Some(0.5));
    }

    #[test]
    fn reports_errors_and_panics() {
        let failing: Job<()> = Job::spawn("t", |_| anyhow::bail!("nope"));
        assert_eq!(wait(&failing), Err("nope".to_string()));
        let panicking: Job<()> = Job::spawn("t", |_| panic!("boom"));
        assert!(wait(&panicking).is_err());
    }
}
