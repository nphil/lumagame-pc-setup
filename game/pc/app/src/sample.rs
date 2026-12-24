//! Looking at the PC only while somebody looks: once a second with a page open or right after `/now` was
//! asked for, and not at all otherwise.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::app::App;
use crate::store::log;

const AFTER_ASKED: Duration = Duration::from_secs(5);
/// Parts and games change seldom; with a page open they are looked at this often.
const SLOW: Duration = Duration::from_secs(30);

pub fn should_sample(listeners: usize, asked: Option<Instant>, now: Instant) -> bool {
    listeners > 0 || asked.is_some_and(|at| now.duration_since(at) < AFTER_ASKED)
}

#[derive(Default)]
pub struct Watch {
    asked: Mutex<Option<Instant>>,
    wake: Condvar,
    stop: AtomicBool,
}

impl Watch {
    /// Somebody looks.
    pub fn asked(&self) {
        *self.asked.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        self.wake.notify_all();
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.wake.notify_all();
    }

    /// Waits until somebody looks; `false` when the program ends.
    fn wait(&self, listeners: impl Fn() -> usize) -> bool {
        let mut asked = self.asked.lock().unwrap_or_else(|e| e.into_inner());
        while !self.stop.load(Ordering::Relaxed) && !should_sample(listeners(), *asked, Instant::now()) {
            asked = self.wake.wait(asked).unwrap_or_else(|e| e.into_inner());
        }
        !self.stop.load(Ordering::Relaxed)
    }
}

/// Raised when an update was started.
#[derive(Default)]
pub struct Signal {
    raised: Mutex<bool>,
    wake: Condvar,
}

impl Signal {
    pub fn raise(&self) {
        *self.raised.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.wake.notify_all();
    }

    fn wait(&self) {
        let mut raised = self.raised.lock().unwrap_or_else(|e| e.into_inner());
        while !*raised {
            raised = self.wake.wait(raised).unwrap_or_else(|e| e.into_inner());
        }
        *raised = false;
    }
}

/// While an update runs, the helper is asked once a second how it goes; otherwise it is not asked at all. Once
/// at the start too, since one may have run while this service did not, and the helper may not answer yet then.
pub fn start_updates(app: Arc<App>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        loop {
            let mut misses = 0;
            loop {
                match app.follow_updates() {
                    Ok(false) => break,
                    Ok(true) => misses = 0,
                    Err(_) if misses < 60 => misses += 1,
                    Err(why) => {
                        log(&format!("how the update goes is not known: {why}"));
                        break;
                    }
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            app.update_started.wait();
        }
    })
}

/// The sampling thread. It sleeps on a condition while nobody looks, so it costs no processor time then.
pub fn start(app: Arc<App>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut slow: Option<Instant> = None;
        while app.watch.wait(|| app.listeners()) {
            app.sample();
            if app.listeners() > 0 && slow.is_none_or(|at| at.elapsed() >= SLOW) {
                slow = Some(Instant::now());
                app.publish_slow();
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    })
}

/// Once a day each release list is asked. The thread wakes hourly, so that a day missed while somebody played
/// or the PC had no network is made up soon.
pub fn start_daily(app: Arc<App>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        // Soon after the start, but not while the PC is still busy starting.
        std::thread::sleep(Duration::from_secs(60));
        loop {
            app.check_newest(false);
            std::thread::sleep(Duration::from_secs(3600));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampling_stops_when_nobody_looks() {
        let asked = Instant::now();
        assert!(!should_sample(0, None, asked));
        assert!(should_sample(0, Some(asked), asked + Duration::from_secs(4)));
        assert!(!should_sample(0, Some(asked), asked + Duration::from_secs(5)));
        assert!(should_sample(1, None, asked));
    }
}
