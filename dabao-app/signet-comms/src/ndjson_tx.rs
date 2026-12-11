//! Whole-line TX ownership and bounded USB backpressure, independent of Xous.
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

#[derive(Default)]
pub struct LineTx {
    writing: Mutex<()>,
    pending: Mutex<Vec<u8>>,
    replies_waiting: AtomicUsize,
}

// Register before waiting on the writer. Mutex fairness is not guaranteed, so
// telemetry must yield explicitly at the next complete NDJSON frame boundary.
struct ReplyWaiting<'a>(&'a AtomicUsize);

impl Drop for ReplyWaiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

// On Dabao's high-speed CDC endpoint, back-to-back full 512-byte packets
// duplicated bytes and eventually stalled the serial link on silicon. Pace
// smaller writes so the service can complete short USB transfers between calls.
const USB_TX_CHUNK_BYTES: usize = 128;
const USB_TX_CHUNK_GAP_MS: usize = 3;

pub trait SerialTx {
    fn configured(&self) -> bool;
    fn send(&self, bytes: &[u8]) -> Result<usize, ()>;
    fn elapsed_ms(&self) -> u64;
    fn sleep_ms(&self, ms: usize) -> Result<(), ()>;
}

pub fn send_line(serial: &impl SerialTx, bytes: &[u8], tx: &LineTx, telemetry: bool) -> bool {
    let _reply_waiting = if telemetry {
        if tx.replies_waiting.load(Ordering::SeqCst) != 0 {
            return false;
        }
        None
    } else {
        tx.replies_waiting.fetch_add(1, Ordering::SeqCst);
        Some(ReplyWaiting(&tx.replies_waiting))
    };
    // The guard owns the complete line, including any previous partial tail.
    let guard = if telemetry {
        tx.writing.try_lock().ok()
    } else {
        tx.writing.lock().ok()
    };
    let Some(_guard) = guard else {
        return false;
    };
    // A reply may have registered between the first check and try_lock().
    if telemetry && tx.replies_waiting.load(Ordering::SeqCst) != 0 {
        return false;
    }
    let Ok(mut pending) = tx.pending.lock() else {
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
            let end = (p_off + USB_TX_CHUNK_BYTES).min(pending.len());
            match serial.send(&pending[p_off..end]) {
                Ok(0) if p_stalls < 64 && serial.configured() => {
                    p_stalls += 1;
                    if serial.sleep_ms(2).is_err() {
                        pending.drain(..p_off);
                        return false;
                    }
                }
                Ok(n) if n > 0 && n <= end - p_off => {
                    p_off += n;
                    if serial.sleep_ms(USB_TX_CHUNK_GAP_MS).is_err() && p_off < pending.len() {
                        pending.drain(..p_off);
                        return false;
                    }
                }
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
        let end = (offset + USB_TX_CHUNK_BYTES).min(bytes.len());
        match serial.send(&bytes[offset..end]) {
            Ok(0) if stalls < max_stalls && serial.configured() => {
                stalls += 1;
                if serial.sleep_ms(2).is_err() {
                    if started && serial.configured() {
                        pending.extend_from_slice(&bytes[offset..]);
                    }
                    return false;
                }
            }
            Ok(n) if n > 0 && n <= end - offset => {
                offset += n;
                if serial.sleep_ms(USB_TX_CHUNK_GAP_MS).is_err() && offset < bytes.len() {
                    if serial.configured() {
                        pending.extend_from_slice(&bytes[offset..]);
                    }
                    return false;
                }
            }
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
    use std::{collections::VecDeque, sync::atomic::AtomicU64};

    struct Fake {
        bytes: Mutex<Vec<u8>>,
        calls: Mutex<Vec<(usize, u64)>>,
        accepts: Mutex<VecDeque<usize>>,
        now: AtomicU64,
        configured: bool,
    }

    impl Fake {
        fn new(accepts: &[usize]) -> Self {
            Self {
                bytes: Mutex::new(Vec::new()),
                calls: Mutex::new(Vec::new()),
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
            self.calls
                .lock()
                .unwrap()
                .push((bytes.len(), self.elapsed_ms()));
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
        let tx = LineTx::default();
        let a = b"{\"frame\":\"pong\"}\n";
        let b = b"{\"frame\":\"receipt\"}\n";
        std::thread::scope(|s| {
            s.spawn(|| assert!(send_line(&serial, a, &tx, false)));
            s.spawn(|| assert!(send_line(&serial, b, &tx, false)));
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
        let tx = LineTx::default();
        let _guard = tx.writing.lock().unwrap();
        assert!(!send_line(&serial, b"tick\n", &tx, true));
        assert!(serial.bytes.lock().unwrap().is_empty());
    }

    #[test]
    fn announced_reply_prevents_telemetry_from_claiming_free_writer() {
        let serial = Fake::new(&[]);
        let tx = LineTx::default();
        tx.replies_waiting.store(1, Ordering::SeqCst);
        assert!(!send_line(&serial, b"tick\n", &tx, true));
        assert!(serial.bytes.lock().unwrap().is_empty());
    }

    #[test]
    fn waiting_reply_blocks_new_telemetry_at_frame_boundary() {
        let serial = Fake::new(&[]);
        let tx = LineTx::default();
        let guard = tx.writing.lock().unwrap();
        std::thread::scope(|scope| {
            let reply = scope.spawn(|| send_line(&serial, b"pong\n", &tx, false));
            // Wait for the reply's explicit announcement, not scheduler timing.
            while tx.replies_waiting.load(Ordering::SeqCst) == 0 {
                std::thread::yield_now();
            }
            assert!(!send_line(&serial, b"tick\n", &tx, true));
            drop(guard);
            assert!(reply.join().unwrap());
        });
        assert_eq!(*serial.bytes.lock().unwrap(), b"pong\n");
        assert_eq!(tx.replies_waiting.load(Ordering::SeqCst), 0);
        assert!(send_line(&serial, b"tick\n", &tx, true));
    }

    #[test]
    fn started_telemetry_finishes_whole_line_before_next_receipt() {
        let serial = Fake::new(&[2, 0, 0, 0]);
        let tx = LineTx::default();
        assert!(send_line(&serial, b"tick\n", &tx, true));
        assert!(send_line(&serial, b"receipt\n", &tx, false));
        assert_eq!(*serial.bytes.lock().unwrap(), b"tick\nreceipt\n");
        assert!(tx.pending.lock().unwrap().is_empty());
    }

    #[test]
    fn full_frame_telemetry_and_pong_use_paced_short_writes() {
        let serial = Fake::new(&[usize::MAX; 32]);
        let tx = LineTx::default();
        let mut frame = vec![b'x'; 2243];
        frame.push(b'\n');
        assert!(send_line(&serial, &frame, &tx, true));
        assert!(send_line(&serial, b"pong\n", &tx, false));
        assert_eq!(
            *serial.bytes.lock().unwrap(),
            [frame.as_slice(), b"pong\n"].concat()
        );
        let calls = serial.calls.lock().unwrap();
        assert!(calls.iter().all(|&(size, _)| size <= USB_TX_CHUNK_BYTES));
        assert!(calls
            .windows(2)
            .all(|pair| pair[1].1 - pair[0].1 >= USB_TX_CHUNK_GAP_MS as u64));
    }

    #[test]
    fn telemetry_drops_before_first_byte_on_backpressure() {
        let serial = Fake::new(&[0, 0, 0, 0]);
        let tx = LineTx::default();
        assert!(!send_line(&serial, b"tick\n", &tx, true));
        assert!(serial.bytes.lock().unwrap().is_empty());
        assert!(tx.pending.lock().unwrap().is_empty());
    }

    #[test]
    fn disconnected_usb_is_not_written() {
        let mut serial = Fake::new(&[]);
        serial.configured = false;
        assert!(!send_line(&serial, b"tick\n", &LineTx::default(), true));
        assert!(serial.bytes.lock().unwrap().is_empty());
    }
}
