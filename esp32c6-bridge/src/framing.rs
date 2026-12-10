//! Allocation-free NDJSON framing. The 4096-byte wire limit includes LF.
//! This diagnostic bridge checks UTF-8 and object delimiters, not the v1 schema.

pub const MAX_FRAME_BYTES: usize = 4096;
pub const NOTIFY_BYTES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameEvent {
    Object { rx_bytes: usize, checksum: u32 },
    InvalidObject,
    Overflow,
}

pub struct LineFramer {
    bytes: [u8; MAX_FRAME_BYTES],
    len: usize,
    dropping: bool,
}

impl Default for LineFramer {
    fn default() -> Self {
        Self::new()
    }
}

impl LineFramer {
    pub const fn new() -> Self {
        Self {
            bytes: [0; MAX_FRAME_BYTES],
            len: 0,
            dropping: false,
        }
    }

    /// Call on disconnect so no partial line crosses a client boundary.
    pub fn reset(&mut self) {
        self.bytes.fill(0);
        self.len = 0;
        self.dropping = false;
    }

    /// Emit at most one event per byte, including multiple lines in one write.
    /// Overflow emits once, at LF, after discarding the entire oversized line.
    pub fn push(&mut self, byte: u8) -> Option<FrameEvent> {
        if byte == b'\n' {
            let result = if self.dropping {
                FrameEvent::Overflow
            } else {
                let line = &self.bytes[..self.len];
                match core::str::from_utf8(line) {
                    Ok(text) if text.trim().starts_with('{') && text.trim().ends_with('}') => {
                        FrameEvent::Object {
                            rx_bytes: self.len + 1,
                            // Diagnostic metadata only; this is not authentication.
                            checksum: line.iter().fold(0u32, |sum, b| sum.wrapping_add(*b as u32)),
                        }
                    }
                    _ => FrameEvent::InvalidObject,
                }
            };
            self.reset();
            return Some(result);
        }
        if !self.dropping {
            // Reserve one byte of the wire limit for the mandatory LF.
            if self.len < MAX_FRAME_BYTES - 1 {
                self.bytes[self.len] = byte;
                self.len += 1;
            } else {
                self.dropping = true;
            }
        }
        None
    }
}

/// Conservative ATT default: every chunk fits MTU 23, even after MTU exchange.
pub fn notification_chunks(frame: &[u8]) -> core::slice::Chunks<'_, u8> {
    frame.chunks(NOTIFY_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(framer: &mut LineFramer, bytes: &[u8]) -> std::vec::Vec<FrameEvent> {
        bytes.iter().filter_map(|b| framer.push(*b)).collect()
    }

    #[test]
    fn every_chunk_boundary_preserves_utf8_crlf_and_length() {
        let line = "{\"frame\":\"challenge\",\"preview\":\"€\"}\r\n".as_bytes();
        for split in 0..=line.len() {
            let mut f = LineFramer::new();
            let mut events = feed(&mut f, &line[..split]);
            events.extend(feed(&mut f, &line[split..]));
            assert_eq!(events.len(), 1);
            assert!(
                matches!(events[0], FrameEvent::Object { rx_bytes, .. } if rx_bytes == line.len())
            );
        }
    }

    #[test]
    fn exact_limit_includes_lf_and_one_more_byte_overflows() {
        for length in [MAX_FRAME_BYTES - 1, MAX_FRAME_BYTES, MAX_FRAME_BYTES + 1] {
            let mut bytes = std::vec![b' '; length];
            bytes[0] = b'{';
            bytes[length - 2] = b'}';
            bytes[length - 1] = b'\n';
            let events = feed(&mut LineFramer::new(), &bytes);
            if length <= MAX_FRAME_BYTES {
                assert!(
                    matches!(events[0], FrameEvent::Object { rx_bytes, .. } if rx_bytes == length)
                );
            } else {
                assert_eq!(events, [FrameEvent::Overflow]);
            }
        }
    }

    #[test]
    fn overflow_discards_until_lf_once_and_recovers_in_same_write() {
        let mut f = LineFramer::new();
        assert!(feed(&mut f, &std::vec![b'x'; MAX_FRAME_BYTES * 3]).is_empty());
        assert_eq!(
            feed(&mut f, b"{}\n{}\n"),
            [
                FrameEvent::Overflow,
                FrameEvent::Object {
                    rx_bytes: 3,
                    checksum: 248
                }
            ]
        );
    }

    #[test]
    fn rejects_blank_non_object_and_invalid_utf8_then_recovers() {
        let events = feed(&mut LineFramer::new(), b"\n\r\n[]\n{\xff}\n{}\n");
        assert_eq!(events[..4], [FrameEvent::InvalidObject; 4]);
        assert_eq!(
            events[4],
            FrameEvent::Object {
                rx_bytes: 3,
                checksum: 248
            }
        );
    }

    #[test]
    fn disconnect_clears_partial_and_overflow_state() {
        for input in [
            b"{\"partial\":".as_slice(),
            &std::vec![b'x'; MAX_FRAME_BYTES + 5],
        ] {
            let mut f = LineFramer::new();
            assert!(feed(&mut f, input).is_empty());
            f.reset();
            assert_eq!(
                feed(&mut f, b"{}\n"),
                [FrameEvent::Object {
                    rx_bytes: 3,
                    checksum: 248
                }]
            );
        }
    }

    #[test]
    fn notification_chunks_reassemble_exactly_with_lf_only_at_end() {
        for length in [1, 19, 20, 21, 40, 4096] {
            let mut frame = std::vec![b'x'; length];
            frame[length - 1] = b'\n';
            let chunks: std::vec::Vec<_> = notification_chunks(&frame).collect();
            assert!(chunks.iter().all(|c| !c.is_empty() && c.len() <= 20));
            assert_eq!(chunks.concat(), frame);
        }
        assert_eq!(notification_chunks(b"").count(), 0);
    }
}
