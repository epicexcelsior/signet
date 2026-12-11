//! Whole-line TX ownership and bounded USB backpressure, independent of Xous.
use std::sync::Mutex;

pub trait SerialTx {
    fn configured(&self) -> bool;
    fn send(&self, bytes: &[u8]) -> Result<usize, ()>;
    fn elapsed_ms(&self) -> u64;
    fn sleep_ms(&self, ms: usize) -> Result<(), ()>;
}

pub fn send_line(
    serial: &impl SerialTx,
    bytes: &[u8],
    tx: &Mutex<()>,
    pending: &Mutex<Vec<u8>>,
    telemetry: bool,
) -> bool {
    // Telemetry never waits behind a receipt. The guard owns all whole-line writes.
    let guard = if telemetry {
        tx.try_lock().ok()
    } else {
        tx.lock().ok()
    };
    let Some(_guard) = guard else {
        return false;
    };
    let Ok(mut pending) = pending.lock() else {
        return false;
    };
    if !serial.configured() {
        pending.clear();
        return false;
    }
    // Finish any previously started line before starting another frame so a
    // truncated JSON prefix is never emitted before a receipt or pong.
    if !pending.is_empty() {
        let mut p_off = 0;
        let mut p_stalls = 0;
        let p_deadline = serial.elapsed_ms().saturating_add(250);
        while p_off < pending.len() {
            if serial.elapsed_ms() > p_deadline || !serial.configured() {
                if !serial.configured() {
                    pending.clear();
                } else {
                    pending.drain(..p_off);
                }
                return false;
            }
            match serial.send(&pending[p_off..]) {
                Ok(0) if p_stalls < 64 && serial.configured() => {
                    p_stalls += 1;
                    if serial.sleep_ms(2).is_err() {
                        pending.drain(..p_off);
                        return false;
                    }
                }
                Ok(n) if n > 0 && n <= pending.len() - p_off => p_off += n,
                _ => {
                    if !serial.configured() {
                        pending.clear();
                    } else {
                        pending.drain(..p_off);
                    }
                    return false;
                }
            }
        }
        pending.clear();
    }
    let mut offset = 0;
    let mut stalls = 0;
    let start = serial.elapsed_ms();
    while offset < bytes.len() {
        // Drop telemetry only BEFORE its first byte enters USB TX. Once byte 0
        // is on the wire, finish the full NDJSON line so framing stays valid.
        let started = offset > 0;
        let max_stalls = if telemetry && !started { 2 } else { 64 };
        let deadline = start.saturating_add(if telemetry && !started { 8 } else { 250 });
        if serial.elapsed_ms() > deadline {
            if started && serial.configured() {
                pending.extend_from_slice(&bytes[offset..]);
            }
            return false;
        }
        match serial.send(&bytes[offset..]) {
            Ok(0) if stalls < max_stalls && serial.configured() => {
                stalls += 1;
                if serial.sleep_ms(2).is_err() {
                    if started && serial.configured() {
                        pending.extend_from_slice(&bytes[offset..]);
                    }
                    return false;
                }
            }
            Ok(n) if n > 0 && n <= bytes.len() - offset => offset += n,
            _ => {
                if started && serial.configured() {
                    pending.extend_from_slice(&bytes[offset..]);
                }
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::VecDeque,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Fake {
        bytes: Mutex<Vec<u8>>,
        accepts: Mutex<VecDeque<usize>>,
        now: AtomicU64,
        configured: bool,
    }

    impl Fake {
        fn new(accepts: &[usize]) -> Self {
            Self {
                bytes: Mutex::new(Vec::new()),
                accepts: Mutex::new(accepts.iter().copied().collect()),
                now: AtomicU64::new(0),
                configured: true,
            }
        }
    }

    impl SerialTx for Fake {
        fn configured(&self) -> bool {
            self.configured
        }
        fn send(&self, bytes: &[u8]) -> Result<usize, ()> {
            let n = self
                .accepts
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(1)
                .min(bytes.len());
            self.bytes.lock().unwrap().extend_from_slice(&bytes[..n]);
            std::thread::yield_now();
            Ok(n)
        }
        fn elapsed_ms(&self) -> u64 {
            self.now.load(Ordering::Relaxed)
        }
        fn sleep_ms(&self, ms: usize) -> Result<(), ()> {
            self.now.fetch_add(ms as u64, Ordering::Relaxed);
            Ok(())
        }
    }

    #[test]
    fn concurrent_short_writes_never_interleave_lines() {
        let serial = Fake::new(&[]);
        let tx = Mutex::new(());
        let pending = Mutex::new(Vec::new());
        let a = b"{\"frame\":\"pong\"}\n";
        let b = b"{\"frame\":\"receipt\"}\n";
        std::thread::scope(|s| {
            s.spawn(|| assert!(send_line(&serial, a, &tx, &pending, false)));
            s.spawn(|| assert!(send_line(&serial, b, &tx, &pending, false)));
        });
        let bytes = serial.bytes.lock().unwrap();
        assert!(
            *bytes == [a.as_slice(), b.as_slice()].concat()
                || *bytes == [b.as_slice(), a.as_slice()].concat()
        );
    }

    #[test]
    fn telemetry_drops_on_lock_contention_without_writing() {
        let serial = Fake::new(&[]);
        let tx = Mutex::new(());
        let _guard = tx.lock().unwrap();
        assert!(!send_line(
            &serial,
            b"tick\n",
            &tx,
            &Mutex::new(Vec::new()),
            true
        ));
        assert!(serial.bytes.lock().unwrap().is_empty());
    }

    #[test]
    fn started_telemetry_finishes_whole_line_before_next_receipt() {
        let serial = Fake::new(&[2, 0, 0, 0]);
        let tx = Mutex::new(());
        let pending = Mutex::new(Vec::new());
        assert!(send_line(&serial, b"tick\n", &tx, &pending, true));
        assert!(send_line(&serial, b"receipt\n", &tx, &pending, false));
        assert_eq!(*serial.bytes.lock().unwrap(), b"tick\nreceipt\n");
        assert!(pending.lock().unwrap().is_empty());
    }

    #[test]
    fn telemetry_drops_before_first_byte_on_backpressure() {
        let serial = Fake::new(&[0, 0, 0, 0]);
        let tx = Mutex::new(());
        let pending = Mutex::new(Vec::new());
        assert!(!send_line(&serial, b"tick\n", &tx, &pending, true));
        assert!(serial.bytes.lock().unwrap().is_empty());
        assert!(pending.lock().unwrap().is_empty());
    }

    #[test]
    fn disconnected_usb_is_not_written() {
        let mut serial = Fake::new(&[]);
        serial.configured = false;
        assert!(!send_line(
            &serial,
            b"tick\n",
            &Mutex::new(()),
            &Mutex::new(Vec::new()),
            true
        ));
        assert!(serial.bytes.lock().unwrap().is_empty());
    }
}
