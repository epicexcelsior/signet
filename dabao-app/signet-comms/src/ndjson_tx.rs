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
    dirty: &Mutex<bool>,
    telemetry: bool,
) -> bool {
    // Telemetry never waits behind a receipt. The guard owns all short writes.
    let guard = if telemetry {
        tx.try_lock().ok()
    } else {
        tx.lock().ok()
    };
    let Some(_guard) = guard else {
        return false;
    };
    let Ok(mut dirty) = dirty.lock() else {
        return false;
    };
    if !serial.configured() {
        return false;
    }
    // Delimit an interrupted line before another frame, including a receipt.
    if *dirty {
        if serial.send(b"\n") != Ok(1) {
            return false;
        }
        *dirty = false;
    }
    let mut offset = 0;
    let mut stalls = 0;
    let max_stalls = if telemetry { 2 } else { 64 };
    let deadline = serial
        .elapsed_ms()
        .saturating_add(if telemetry { 8 } else { 250 });
    while offset < bytes.len() {
        if serial.elapsed_ms() > deadline {
            *dirty = offset > 0;
            return false;
        }
        match serial.send(&bytes[offset..]) {
            Ok(0) if stalls < max_stalls && serial.configured() => {
                stalls += 1;
                if serial.sleep_ms(2).is_err() {
                    *dirty = offset > 0;
                    return false;
                }
            }
            Ok(n) if n > 0 && n <= bytes.len() - offset => offset += n,
            _ => {
                *dirty = offset > 0;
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
        let dirty = Mutex::new(false);
        let a = b"{\"frame\":\"pong\"}\n";
        let b = b"{\"frame\":\"receipt\"}\n";
        std::thread::scope(|s| {
            s.spawn(|| assert!(send_line(&serial, a, &tx, &dirty, false)));
            s.spawn(|| assert!(send_line(&serial, b, &tx, &dirty, false)));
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
            &Mutex::new(false),
            true
        ));
        assert!(serial.bytes.lock().unwrap().is_empty());
    }

    #[test]
    fn partial_telemetry_is_delimited_before_next_receipt() {
        let serial = Fake::new(&[2, 0, 0, 0]);
        let tx = Mutex::new(());
        let dirty = Mutex::new(false);
        assert!(!send_line(&serial, b"tick\n", &tx, &dirty, true));
        assert_eq!(serial.elapsed_ms(), 4);
        assert!(send_line(&serial, b"receipt\n", &tx, &dirty, false));
        assert_eq!(*serial.bytes.lock().unwrap(), b"ti\nreceipt\n");
        assert!(!*dirty.lock().unwrap());
    }

    #[test]
    fn disconnected_usb_is_not_written() {
        let mut serial = Fake::new(&[]);
        serial.configured = false;
        assert!(!send_line(
            &serial,
            b"tick\n",
            &Mutex::new(()),
            &Mutex::new(false),
            true
        ));
        assert!(serial.bytes.lock().unwrap().is_empty());
    }
}
