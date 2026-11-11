//! Activity-scoped display inhibition. Platform guards own the OS resource;
//! this worker owns its lifetime and keeps native calls off the tool dispatcher.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub const KEEP_DISPLAY_AWAKE_ENV: &str = "CUA_DRIVER_KEEP_DISPLAY_AWAKE";
pub const DEFAULT_IDLE_WINDOW: Duration = Duration::from_secs(600);

/// Parse the shared macOS/Linux setting, or `None` when disabled.
pub fn idle_window_from_env(value: Option<&str>) -> Option<Duration> {
    let Some(raw) = value.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Some(DEFAULT_IDLE_WINDOW);
    };
    match raw.to_ascii_lowercase().as_str() {
        "0" | "off" | "false" | "no" => None,
        "on" | "true" | "yes" => Some(DEFAULT_IDLE_WINDOW),
        other => match other.parse::<u64>() {
            Ok(0) => None,
            Ok(secs) => Some(Duration::from_secs(secs.min(86_400))),
            Err(_) => {
                tracing::warn!(
                    "{KEEP_DISPLAY_AWAKE_ENV}={raw:?} is not a number of seconds or off; using the default"
                );
                Some(DEFAULT_IDLE_WINDOW)
            }
        },
    }
}

/// An idle worker holds at most one native guard, acquired only after activity.
/// Dropping this handle or reaching the idle deadline drops the native guard.
pub struct ActivityGuard {
    activity: Sender<Instant>,
}

impl ActivityGuard {
    pub fn start<G: 'static>(
        idle: Duration,
        acquire: impl Fn() -> Option<G> + Send + 'static,
    ) -> std::io::Result<Self> {
        let (activity, receiver) = mpsc::channel::<Instant>();
        std::thread::Builder::new()
            .name("cua-display-awake".into())
            .spawn(move || {
                while let Ok(mut last_activity) = receiver.recv() {
                    let mut held = acquire();
                    while let Some(wait) = remaining(last_activity.elapsed(), idle) {
                        match receiver.recv_timeout(wait) {
                            Ok(activity) => {
                                last_activity = activity;
                                if held.is_none() {
                                    held = acquire();
                                }
                            }
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    drop(held);
                }
            })?;
        Ok(Self { activity })
    }

    /// Queue the dispatch timestamp without waiting for the native backend.
    pub fn note_activity(&self) {
        let _ = self.activity.send(Instant::now());
    }
}

fn remaining(elapsed: Duration, idle: Duration) -> Option<Duration> {
    idle.checked_sub(elapsed).filter(|left| !left.is_zero())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_defaults_to_ten_minutes_and_can_be_turned_off() {
        assert_eq!(DEFAULT_IDLE_WINDOW, Duration::from_secs(600));
        for value in [None, Some(""), Some("on"), Some(" TRUE "), Some("yes")] {
            assert_eq!(idle_window_from_env(value), Some(DEFAULT_IDLE_WINDOW));
        }
        for off in ["0", "00", "off", "FALSE", "no"] {
            assert_eq!(idle_window_from_env(Some(off)), None, "{off}");
        }
        assert_eq!(
            idle_window_from_env(Some("120")),
            Some(Duration::from_secs(120))
        );
        assert_eq!(
            idle_window_from_env(Some("999999")),
            Some(Duration::from_secs(86_400))
        );
        assert_eq!(
            idle_window_from_env(Some("soon")),
            Some(DEFAULT_IDLE_WINDOW)
        );
    }

    struct Lease(mpsc::Sender<&'static str>);
    impl Drop for Lease {
        fn drop(&mut self) {
            let _ = self.0.send("released");
        }
    }

    #[test]
    fn activity_acquires_renews_expires_and_reacquires_one_guard() {
        let (events, observed) = mpsc::channel();
        let guard = ActivityGuard::start(Duration::from_millis(500), move || {
            events.send("held").unwrap();
            Some(Lease(events.clone()))
        })
        .unwrap();
        assert_eq!(observed.try_recv(), Err(mpsc::TryRecvError::Empty));
        guard.note_activity();
        assert_eq!(
            observed.recv_timeout(Duration::from_secs(2)).unwrap(),
            "held"
        );
        std::thread::sleep(Duration::from_millis(300));
        guard.note_activity();
        // Past the first deadline, but before the renewed deadline.
        assert_eq!(
            observed.recv_timeout(Duration::from_millis(300)),
            Err(RecvTimeoutError::Timeout)
        );
        assert_eq!(
            observed.recv_timeout(Duration::from_secs(2)).unwrap(),
            "released"
        );
        guard.note_activity();
        assert_eq!(
            observed.recv_timeout(Duration::from_secs(2)).unwrap(),
            "held"
        );
        drop(guard);
        assert_eq!(
            observed.recv_timeout(Duration::from_secs(2)).unwrap(),
            "released"
        );
    }
}
