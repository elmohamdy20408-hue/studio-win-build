//! Diagnostic-only host observations. Event times are not GPU fault times.
use std::{
    collections::VecDeque,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};
const CAP: usize = 256;
#[derive(Clone, Debug)]
struct Event {
    seq: u64,
    micros: u128,
    kind: &'static str,
    value: u64,
}
struct Buffer {
    events: VecDeque<Event>,
    first: Option<Event>,
    seq: u64,
    dropped: u64,
}
impl Buffer {
    fn new() -> Self {
        Self {
            events: VecDeque::with_capacity(CAP),
            first: None,
            seq: 0,
            dropped: 0,
        }
    }
    fn push(&mut self, kind: &'static str, value: u64, fault: bool, micros: u128) {
        self.seq += 1;
        let e = Event {
            seq: self.seq,
            micros,
            kind,
            value,
        };
        if fault && self.first.is_none() {
            self.first = Some(e.clone());
        }
        if self.events.len() == CAP {
            self.events.pop_front();
            self.dropped += 1;
        }
        self.events.push_back(e);
    }
}
struct Trace {
    start: Instant,
    buffer: Mutex<Buffer>,
    waits: bool,
}
static TRACE: OnceLock<Trace> = OnceLock::new();
static MISSED: AtomicU64 = AtomicU64::new(0);
fn trace() -> Option<&'static Trace> {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("ELMO_FAULT_TRACE").is_some()) {
        return None;
    }
    Some(TRACE.get_or_init(|| Trace {
        start: Instant::now(),
        buffer: Mutex::new(Buffer::new()),
        waits: std::env::var("ELMO_FAULT_TRACE").as_deref() == Ok("wait"),
    }))
}
/// Callbacks only try a lock and append fixed-size observations. Never poll or flush here.
pub(crate) fn record(kind: &'static str, value: u64, fault: bool) {
    if let Some(t) = trace() {
        if let Ok(mut b) = t.buffer.try_lock() {
            b.push(kind, value, fault, t.start.elapsed().as_micros());
        } else {
            MISSED.fetch_add(1, Ordering::Relaxed);
        }
    }
}
/// Optional altered-timing experiment, not production-faithful observation.
pub(crate) fn waits_allowed() -> bool {
    trace().is_some_and(|t| t.waits && t.start.elapsed().as_secs() < 30)
}
/// Flush from ordinary host code, never from callbacks. Existing application logs hold error text.
pub(crate) fn flush() {
    if let Some(t) = trace() {
        if let Ok(mut b) = t.buffer.try_lock() {
            eprintln!(
                "ELMO_TRACE first={:?} overwritten={} missed_trylock={}",
                b.first,
                b.dropped,
                MISSED.load(Ordering::Relaxed)
            );
            for e in b.events.drain(..) {
                eprintln!(
                    "ELMO_TRACE seq={} host_us={} kind={} value={}",
                    e.seq, e.micros, e.kind, e.value
                );
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_and_first_preserved() {
        let mut b = Buffer::new();
        b.push("first", 0, true, 1);
        for n in 0..1000 {
            b.push("later", n, true, 2);
        }
        assert_eq!(b.events.len(), CAP);
        assert_eq!(b.first.as_ref().unwrap().kind, "first");
        assert_eq!(b.dropped, 1001 - CAP as u64);
    }
    #[test]
    fn nonfault_does_not_latch() {
        let mut b = Buffer::new();
        b.push("host", 0, false, 0);
        assert!(b.first.is_none());
    }
}
