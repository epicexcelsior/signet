//! Untrusted BLE byte transport. A persistent Bleak/BlueZ subprocess owns GATT;
//! the host still verifies every approval against the pinned Dabao public key.

use std::io::{self, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use signet_proto::{
    signing_digest, ActionKind, ChallengeRequest, HeartbeatPing, HeartbeatPong, SignedReceipt,
    WireFrame, HEARTBEAT_TIMEOUT_MS, MAX_CHALLENGE_TTL_MS, MAX_FRAME_BYTES, PROTOCOL_VERSION,
};

use crate::crypto::verify_receipt;
use crate::transport::{now_ms, SignetTransport, UsbSerialTransport};

// Matches scripts/verify_esp32c6_ble.py. No shell, package installation, pairing,
// or signing keys are involved. Install Bleak separately in the host Python env.
const BLEAK_RELAY: &str = r#"
import asyncio, sys
from bleak import BleakClient, BleakScanner
SERVICE = '8e7f1a10-b2c3-4d5e-9f60-7369676e0001'
RX = '8e7f1a10-b2c3-4d5e-9f60-7369676e0002'
TX = '8e7f1a10-b2c3-4d5e-9f60-7369676e0003'
STATUS = '8e7f1a10-b2c3-4d5e-9f60-7369676e0004'
BANNER = 'UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6'
async def main():
    device = await BleakScanner.find_device_by_address(sys.argv[1], timeout=15.0)
    if device is None:
        raise RuntimeError('BLE address not found within 15 seconds')
    disconnected = asyncio.Event()
    reader = asyncio.StreamReader(limit=4096)
    await asyncio.get_running_loop().connect_read_pipe(lambda: asyncio.StreamReaderProtocol(reader), sys.stdin.buffer)
    failure = None
    partial = bytearray()
    def notify(_, data):
        nonlocal failure
        if failure is not None:
            return
        try:
            if not 0 < len(data) <= 248:
                raise RuntimeError('invalid notification length')
            for byte in data:
                if len(partial) >= 4096:
                    raise RuntimeError('BLE frame exceeds 4096 bytes')
                partial.append(byte)
                if byte == 10:
                    sys.stdout.buffer.write(partial)
                    sys.stdout.buffer.flush()
                    partial.clear()
        except Exception as error:
            failure = error
            disconnected.set()
    async with BleakClient(device, timeout=10.0, disconnected_callback=lambda _: disconnected.set()) as client:
        if client.services.get_service(SERVICE) is None:
            raise RuntimeError('Signet GATT service missing')
        if bytes(await client.read_gatt_char(STATUS)).decode('utf-8') != BANNER:
            raise RuntimeError('Signet bridge banner mismatch')
        await client.start_notify(TX, notify)
        print('{"ble_ready":true}', flush=True)
        while True:
            read = asyncio.create_task(reader.readline())
            gone = asyncio.create_task(disconnected.wait())
            done, _ = await asyncio.wait([read, gone], return_when=asyncio.FIRST_COMPLETED)
            if gone in done:
                read.cancel()
                raise failure or RuntimeError('BLE disconnected')
            gone.cancel()
            line = read.result()
            if not line:
                return
            if len(line) > 4096 or not line.endswith(b'\n'):
                raise RuntimeError('invalid host NDJSON frame')
            # 20 bytes is safe even when BlueZ does not report negotiated MTU.
            for start in range(0, len(line), 20):
                await asyncio.wait_for(client.write_gatt_char(RX, line[start:start+20], response=True), 3.0)
try:
    asyncio.run(main())
except Exception as error:
    print('Signet BLE: ' + str(error), file=sys.stderr, flush=True)
    sys.exit(1)
"#;

pub struct BleTransport {
    pub address: String,
    pub timeout_ms: u64,
    expected_pubkey: Option<Vec<u8>>,
    link: Option<BleLink>,
}

struct BleLink {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
    pending: Vec<u8>,
}

impl Drop for BleLink {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl BleTransport {
    pub fn new(address: impl Into<String>) -> Self {
        Self {
            address: address.into(),
            timeout_ms: HEARTBEAT_TIMEOUT_MS,
            expected_pubkey: None,
            link: None,
        }
    }

    pub fn with_expected_pubkey(mut self, key: Vec<u8>) -> Self {
        self.expected_pubkey = Some(key);
        self
    }

    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    fn exchange(&mut self, frame: &WireFrame, timeout_ms: u64) -> Result<WireFrame, String> {
        let bytes = UsbSerialTransport::encode_ndjson_frame(frame)?;
        let result = (|| {
            if self.link.is_none() {
                let mut command = Command::new("python3");
                command.args(["-I", "-u", "-X", "utf8", "-c", BLEAK_RELAY, &self.address]);
                // Keep host gateway credentials out of the radio helper. -I also
                // excludes the working directory and PYTHONPATH from imports.
                command.env_clear().env(
                    "PATH",
                    std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
                );
                if let Some(bus) = std::env::var_os("DBUS_SYSTEM_BUS_ADDRESS") {
                    command.env("DBUS_SYSTEM_BUS_ADDRESS", bus);
                }
                self.link = Some(BleLink::spawn(&mut command)?);
            }
            let link = self.link.as_mut().ok_or("BLE link unavailable")?;
            let deadline = Instant::now()
                .checked_add(Duration::from_millis(timeout_ms))
                .ok_or("BLE timeout is too large")?;
            link.write(&bytes, deadline)?;
            loop {
                let line = link.read_line(deadline)?;
                let text = std::str::from_utf8(&line).map_err(|_| "non-UTF8 BLE frame")?;
                match UsbSerialTransport::decode_ndjson_frame(text)? {
                    WireFrame::UiTick(_) => continue,
                    frame => return Ok(frame),
                }
            }
        })();
        if result.is_err() {
            self.link = None;
        }
        result.map_err(|error: String| format!("FAIL-CLOSED: Dabao BLE: {error}"))
    }
}

impl SignetTransport for BleTransport {
    fn expected_pubkey(&self) -> Option<&[u8]> {
        self.expected_pubkey.as_deref()
    }

    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        let ping = WireFrame::Ping(HeartbeatPing {
            v: PROTOCOL_VERSION,
            ts_ms: now_ms(),
        });
        match self.exchange(&ping, self.timeout_ms)? {
            WireFrame::Pong(pong) => Ok(pong),
            _ => {
                self.link = None;
                Err("FAIL-CLOSED: BLE expected a Pong frame".into())
            }
        }
    }

    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        let result = (|| {
            if self.expected_pubkey.is_none() {
                return Err("FAIL-CLOSED: BLE approvals require --expected-pubkey".into());
            }
            if req.expires_ms <= now_ms() || req.ttl_ms > MAX_CHALLENGE_TTL_MS {
                return Err("FAIL-CLOSED: BLE challenge expired or TTL exceeds limit".into());
            }
            self.ping()?;
            let timeout = req
                .ttl_ms
                .saturating_add(self.timeout_ms)
                .min(req.expires_ms.saturating_sub(now_ms()));
            let WireFrame::Receipt(receipt) =
                self.exchange(&WireFrame::Challenge(req.clone()), timeout)?
            else {
                return Err("FAIL-CLOSED: BLE expected a Receipt frame".into());
            };
            verify_receipt(&receipt, self.expected_pubkey.as_deref())
                .map_err(|error| format!("FAIL-CLOSED: BLE receipt verification: {error}"))?;
            let digest = match (&req.kind, &req.eip3009) {
                (ActionKind::X402Payment, Some(intent)) => signing_digest(intent),
                _ => req.action_hash,
            };
            if receipt.challenge_id != req.challenge_id
                || receipt.signed_digest != digest
                || receipt.effective_tier < req.host_claimed_tier
                || now_ms() > req.expires_ms
            {
                return Err("FAIL-CLOSED: BLE receipt does not match the live challenge".into());
            }
            Ok(receipt)
        })();
        if result.is_err() {
            self.link = None;
        }
        result
    }
}

impl BleLink {
    #[cfg(target_os = "linux")]
    fn spawn(command: &mut Command) -> Result<Self, String> {
        use std::os::fd::AsRawFd;
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| {
                format!("start python3/Bleak (install bleak in this Python environment): {e}")
            })?;
        let input = child.stdin.take().ok_or("BLE stdin unavailable")?;
        let output = child.stdout.take().ok_or("BLE stdout unavailable")?;
        let mut link = Self {
            child,
            input,
            output,
            pending: Vec::new(),
        };
        for fd in [link.input.as_raw_fd(), link.output.as_raw_fd()] {
            // These are live owned pipe descriptors. Preserve existing flags.
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
            if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
            {
                return Err(format!(
                    "configure BLE pipe: {}",
                    io::Error::last_os_error()
                ));
            }
        }
        let ready = link.read_line(Instant::now() + Duration::from_secs(30))?;
        if ready != b"{\"ble_ready\":true}\n" {
            return Err("BLE helper did not become ready".into());
        }
        Ok(link)
    }

    #[cfg(not(target_os = "linux"))]
    fn spawn(_command: &mut Command) -> Result<Self, String> {
        Err("BLE transport requires Linux BlueZ".into())
    }

    fn write(&mut self, mut bytes: &[u8], deadline: Instant) -> Result<(), String> {
        while !bytes.is_empty() {
            wait_pipe(&self.input, libc::POLLOUT, deadline)?;
            match self.input.write(bytes) {
                Ok(0) => return Err("BLE helper input closed".into()),
                Ok(count) => bytes = &bytes[count..],
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(format!("BLE write: {e}")),
            }
        }
        Ok(())
    }

    fn read_line(&mut self, deadline: Instant) -> Result<Vec<u8>, String> {
        loop {
            if let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') {
                if end >= MAX_FRAME_BYTES {
                    return Err("BLE frame exceeds 4096 bytes".into());
                }
                return Ok(self.pending.drain(..=end).collect());
            }
            if self.pending.len() >= MAX_FRAME_BYTES {
                return Err("BLE frame exceeds 4096 bytes".into());
            }
            wait_pipe(&self.output, libc::POLLIN, deadline)?;
            let mut chunk = [0; 512];
            match self.output.read(&mut chunk) {
                Ok(0) => return Err("BLE helper disconnected (see Python diagnostic above)".into()),
                Ok(count) => self.pending.extend_from_slice(&chunk[..count]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(format!("BLE read: {e}")),
            }
        }
    }
}

#[cfg(unix)]
fn wait_pipe(
    pipe: &impl std::os::fd::AsRawFd,
    events: i16,
    deadline: Instant,
) -> Result<(), String> {
    loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or("BLE exchange timed out")?;
        let mut poll = libc::pollfd {
            fd: pipe.as_raw_fd(),
            events,
            revents: 0,
        };
        let timeout = remaining.as_millis().max(1).min(i32::MAX as u128) as i32;
        // poll points to one initialized descriptor for the duration of this call.
        let result = unsafe { libc::poll(&mut poll, 1, timeout) };
        if result < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("BLE poll: {error}"));
        }
        if result == 0 {
            return Err("BLE exchange timed out".into());
        }
        if poll.revents & events != 0 {
            return Ok(());
        }
        if poll.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err("BLE helper pipe closed".into());
        }
    }
}

#[cfg(not(unix))]
fn wait_pipe<T>(_pipe: &T, _events: i16, _deadline: Instant) -> Result<(), String> {
    Err("BLE transport requires Linux BlueZ".into())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::crypto::LocalSigner;
    use crate::transport::{MockTuiTransport, TuiDriver};
    use signet_proto::{FrictionInput, PolicyConfig, RiskTier};

    const PONG: &str = "{\"frame\":\"pong\",\"v\":1,\"armed\":true,\"cumulative_spent_micro_usdc\":0,\"device_ts_ms\":42}\n";

    fn mock_link(replies: &[String]) -> BleTransport {
        let script = r#"import json,sys
print('{"ble_ready":true}', flush=True)
replies=json.loads(sys.argv[1])
for line in sys.stdin.buffer:
    if not replies:
        break
    reply=replies.pop(0).encode('utf-8')
    for offset in range(0,len(reply),3):
        sys.stdout.buffer.write(reply[offset:offset+3])
        sys.stdout.buffer.flush()
"#;
        let mut command = Command::new("python3");
        command.args([
            "-I",
            "-u",
            "-c",
            script,
            &serde_json::to_string(replies).unwrap(),
        ]);
        let mut transport = BleTransport::new("mock-radio");
        transport.link = Some(BleLink::spawn(&mut command).unwrap());
        transport
    }

    fn request() -> ChallengeRequest {
        ChallengeRequest {
            v: PROTOCOL_VERSION,
            challenge_id: "ble-test".into(),
            nonce: [1; 32],
            ts_ms: now_ms(),
            expires_ms: now_ms() + 10_000,
            ttl_ms: 10_000,
            kind: ActionKind::ToolCall,
            host_claimed_tier: RiskTier::T1,
            summary_lines: vec!["BLE transport verification".into()],
            action_hash: [2; 32],
            confirm_code: None,
            eip3009: None,
        }
    }

    fn signed(req: &ChallengeRequest) -> (SignedReceipt, Vec<u8>) {
        let signer = LocalSigner::from_bytes(&[7; 32]).unwrap();
        let pin = signer.pubkey_compressed();
        let mut transport = MockTuiTransport::with_signer(
            PolicyConfig::default(),
            signer,
            TuiDriver::scripted(vec![FrictionInput::PressOk], None),
        );
        (transport.request_approval(req).unwrap(), pin)
    }

    fn receipt_line(receipt: &SignedReceipt) -> String {
        String::from_utf8(
            UsbSerialTransport::encode_ndjson_frame(&WireFrame::Receipt(receipt.clone())).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn fragmented_helper_ping_and_pinned_approval_round_trip() {
        let req = request();
        let (receipt, pin) = signed(&req);
        let mut radio = mock_link(&[PONG.into(), receipt_line(&receipt)]).with_expected_pubkey(pin);
        assert_eq!(radio.request_approval(&req).unwrap(), receipt);
    }

    #[test]
    fn radio_cannot_select_or_replace_the_signer_pin() {
        let req = request();
        let (receipt, _) = signed(&req);
        let pin = LocalSigner::from_bytes(&[8; 32])
            .unwrap()
            .pubkey_compressed();
        let mut radio = mock_link(&[PONG.into(), receipt_line(&receipt)]).with_expected_pubkey(pin);
        assert!(radio
            .request_approval(&req)
            .unwrap_err()
            .contains("pinned public key"));
        assert!(BleTransport::new("unused")
            .request_approval(&req)
            .unwrap_err()
            .contains("require --expected-pubkey"));
    }

    #[test]
    fn authenticated_foreign_receipts_fail_challenge_binding() {
        let req = request();
        for mutate_id in [false, true] {
            let mut other = req.clone();
            if mutate_id {
                other.challenge_id = "older-request".into();
            } else {
                other.action_hash = [9; 32];
            }
            let (receipt, pin) = signed(&other);
            let mut radio =
                mock_link(&[PONG.into(), receipt_line(&receipt)]).with_expected_pubkey(pin);
            assert!(radio
                .request_approval(&req)
                .unwrap_err()
                .contains("does not match"));
        }
    }

    #[test]
    fn forged_and_unsigned_receipts_fail_verification() {
        let req = request();
        let (receipt, pin) = signed(&req);
        for signature in [vec![], vec![0; 64]] {
            let mut forged = receipt.clone();
            forged.signature = signature;
            let mut radio =
                mock_link(&[PONG.into(), receipt_line(&forged)]).with_expected_pubkey(pin.clone());
            assert!(radio
                .request_approval(&req)
                .unwrap_err()
                .contains("receipt verification"));
        }
    }

    #[test]
    fn malformed_oversized_and_diagnostic_loopback_frames_fail_closed() {
        for bytes in [
            "not-json\n".to_owned(),
            "x".repeat(4096),
            "{\"bridge\":\"esp32c6-live\"}\n".into(),
        ] {
            let mut radio = mock_link(&[bytes]);
            assert!(radio.ping().unwrap_err().contains("FAIL-CLOSED"));
            assert!(radio.link.is_none());
        }
    }

    #[test]
    fn disconnect_and_timeout_drop_the_process_and_partial_frame() {
        let mut disconnected = mock_link(&[]);
        assert!(disconnected.ping().is_err());
        assert!(disconnected.link.is_none());
        let mut stalled = mock_link(&["{\"frame\":".into()]).with_timeout_ms(30);
        assert!(stalled.ping().unwrap_err().contains("timed out"));
        assert!(stalled.link.is_none());
    }

    #[test]
    fn real_helper_protocol_with_mock_gatt_preserves_chunked_ndjson() {
        // Execute the actual helper against an injected Bleak-compatible radio;
        // this exercises the same UUID, banner, subscribe and chunk-write path.
        let fake = r#"import sys,types,asyncio
module=types.ModuleType('bleak')
class Scanner:
    @staticmethod
    async def find_device_by_address(address, timeout): return address
class Client:
    def __init__(self,*args,**kwargs): self.services=self; self.partial=bytearray()
    async def __aenter__(self): return self
    async def __aexit__(self,*args): pass
    def get_service(self,uuid):
        assert uuid=='8e7f1a10-b2c3-4d5e-9f60-7369676e0001'; return self
    async def read_gatt_char(self,uuid):
        assert uuid.endswith('0004'); return 'UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6'.encode()
    async def start_notify(self,uuid,callback):
        assert uuid.endswith('0003'); self.notify=callback
    async def write_gatt_char(self,uuid,data,response):
        assert uuid.endswith('0002') and response and len(data)<=20
        self.partial.extend(data)
        if self.partial.endswith(b'\n'):
            import json
            assert json.loads(self.partial)['frame']=='ping'
            self.partial.clear()
            reply=b'{"frame":"pong","v":1,"armed":true,"cumulative_spent_micro_usdc":0,"device_ts_ms":42}\n'
            for start in range(0,len(reply),7): self.notify(None,reply[start:start+7])
module.BleakClient=Client; module.BleakScanner=Scanner; sys.modules['bleak']=module
exec(sys.argv[2])
"#;
        let mut command = Command::new("python3");
        command.args(["-I", "-u", "-c", fake, "mock-radio", BLEAK_RELAY]);
        let mut radio = BleTransport::new("mock-radio");
        radio.link = Some(BleLink::spawn(&mut command).unwrap());
        assert_eq!(radio.ping().unwrap().device_ts_ms, 42);
    }
}
