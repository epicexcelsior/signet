#!/usr/bin/env python3
"""Live Signet diagnostic bridge proof. Run with: uv run --with bleak python3 ...

Only connects to SIGNET-BLE and checks its custom service before any write.
No keys, approvals, UART traffic, payments, or Dabao operations are involved.
"""

import argparse
import asyncio
import datetime
import json
import time

from bleak import BleakClient, BleakScanner

NAME = "SIGNET-BLE"
SERVICE = "8e7f1a10-b2c3-4d5e-9f60-7369676e0001"
RX = "8e7f1a10-b2c3-4d5e-9f60-7369676e0002"
TX = "8e7f1a10-b2c3-4d5e-9f60-7369676e0003"
STATUS = "8e7f1a10-b2c3-4d5e-9f60-7369676e0004"
BANNER = "UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6"
MAX_FRAME_BYTES = 4096  # Including the terminating LF; see docs/PROTOCOL.md.


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def ndjson(value):
    return (json.dumps(value, separators=(",", ":"), ensure_ascii=False) + "\n").encode()


async def find_bridge(address=None):
    seen = {}

    def matches(device, advertisement):
        if advertisement.local_name != NAME:
            return False
        if address is not None and device.address.lower() != address.lower():
            return False
        # The C6 puts the name in the advertisement and the UUID in the
        # scan response. BlueZ can report the name before adding the UUID.
        if not any(u.lower() == SERVICE for u in advertisement.service_uuids or []):
            return False
        seen["rssi"] = advertisement.rssi
        seen["uuids"] = advertisement.service_uuids
        return True

    device = await BleakScanner.find_device_by_filter(matches, timeout=20.0)
    require(device is not None, f"No fresh {NAME} advertisement with service {SERVICE} within 20 seconds")
    print(f"SCAN name={NAME} address={device.address} rssi={seen['rssi']} dBm service_uuids={seen['uuids']}", flush=True)
    return device


class Replies:
    def __init__(self):
        self.partial = bytearray()
        self.queue = asyncio.Queue(maxsize=16)
        self.failure = None
        self.chunks = 0

    def notify(self, _characteristic, data):
        # Bleak invokes this callback on the event loop; keep it bounded and
        # surface callback failures to the awaiting test instead of losing them.
        if self.failure is not None:
            return
        try:
            require(0 < len(data) <= 20, f"Notification length {len(data)} exceeds conservative ATT bound")
            self.chunks += 1
            self.partial.extend(data)
            require(len(self.partial) <= MAX_FRAME_BYTES, "Unbounded TX frame")
            while b"\n" in self.partial:
                line, _, rest = self.partial.partition(b"\n")
                self.partial[:] = rest
                value = json.loads(line.decode("utf-8"))
                require(isinstance(value, dict), "TX response is not a JSON object")
                self.queue.put_nowait(value)
        except Exception as error:
            self.failure = error

    async def next(self):
        deadline = asyncio.get_running_loop().time() + 15.0
        while self.queue.empty():
            if self.failure is not None:
                raise self.failure
            require(asyncio.get_running_loop().time() < deadline, "Timed out awaiting complete TX NDJSON frame")
            await asyncio.sleep(0.02)
        if self.failure is not None:
            raise self.failure
        reply = self.queue.get_nowait()
        print("NOTIFY " + json.dumps(reply, ensure_ascii=False, sort_keys=True), flush=True)
        return reply


async def acquire_mtu(client):
    backend = getattr(client, "_backend", None)
    if backend is not None and hasattr(backend, "_acquire_mtu"):
        try:
            await backend._acquire_mtu()
        except Exception:
            pass
    return getattr(client, "mtu_size", 23)


async def inspect(client, test_pre_cccd=False):
    service = client.services.get_service(SERVICE)
    require(service is not None, "Custom Signet service missing")
    for uuid, properties in [(RX, {"write", "write-without-response"}), (TX, {"read", "notify"}), (STATUS, {"read"})]:
        characteristic = service.get_characteristic(uuid)
        require(characteristic is not None, f"Characteristic {uuid} missing from service")
        require(properties <= set(characteristic.properties), f"Incorrect properties for {uuid}")
        print(f"GATT {uuid} properties={characteristic.properties}", flush=True)
    banner = (await client.read_gatt_char(STATUS)).decode("utf-8")
    require(banner == BANNER, f"Unexpected status banner: {banner!r}")
    mtu = await acquire_mtu(client)
    print(f"STATUS {banner} mtu={mtu}", flush=True)
    if test_pre_cccd:
        # Prove writing to RX before enabling CCCD notifications stays healthy (no disconnect/hang).
        pre_frame = ndjson({"frame": "ping", "v": 1, "pre_cccd": True})
        await asyncio.wait_for(client.write_gatt_char(RX, pre_frame[:20], response=True), 5.0)
        await asyncio.wait_for(client.write_gatt_char(RX, pre_frame[20:], response=True), 5.0)
        print("PASS pre-CCCD RX write accepted without disconnect", flush=True)
    replies = Replies()
    await client.start_notify(TX, replies.notify)
    return replies, mtu


async def write(client, frame, response=True, chunk_size=20):
    for start in range(0, len(frame), chunk_size):
        await asyncio.wait_for(
            client.write_gatt_char(RX, frame[start : start + chunk_size], response=response),
            5.0,
        )
        if not response:
            await asyncio.sleep(0.02)


async def expect_object(client, replies, frame, seq=None, response=True, chunk_size=20):
    before = replies.chunks
    await write(client, frame, response=response, chunk_size=chunk_size)
    reply = await replies.next()
    require(reply.get("bridge") == "esp32c6-live", "Incorrect bridge identity")
    require(reply.get("status") == "uart_pending_dabao_pc11_pb3", "Unexpected diagnostic status")
    require(reply.get("zero_keys") is True, "Missing zero-keys assertion")
    require(reply.get("note") == BANNER, "Missing trust-boundary banner")
    require(reply.get("rx_bytes") == len(frame), f"Reassembly byte count mismatch: expected {len(frame)}")
    require(reply.get("checksum") == sum(frame[:-1]) % (2**32), "Reassembly checksum mismatch")
    require(type(reply.get("seq")) is int and reply["seq"] > 0, "Invalid sequence")
    if seq is not None:
        require(reply["seq"] == seq, f"Expected sequence {seq}, got {reply['seq']}")
    require(replies.chunks - before > 1, "Response did not exercise notification chunk reassembly")
    require(replies.queue.empty() and not replies.partial, "Unexpected trailing TX notification bytes")
    print(f"PASS object rx_bytes={len(frame)} seq={reply['seq']} chunk_size={chunk_size} notify_chunks={replies.chunks - before} write_response={response}", flush=True)
    return reply["seq"]


async def expect_error(client, replies, frame, error):
    await write(client, frame)
    reply = await replies.next()
    require(reply == {"bridge": "esp32c6-live", "status": "error", "error": error, "zero_keys": True}, f"Unexpected error response: {reply}")
    require(replies.queue.empty() and not replies.partial, "Unexpected trailing TX bytes after error")
    print(f"PASS rejected rx_bytes={len(frame)} error={error}", flush=True)


async def verify(address):
    print("LIVE ESP32-C6 BLE proof " + datetime.datetime.now(datetime.timezone.utc).isoformat(), flush=True)
    device = await find_bridge(address)
    async with BleakClient(device, timeout=20.0) as client:
        print(f"CONNECTED {device.address}", flush=True)
        replies, mtu = await inspect(client, test_pre_cccd=True)
        ping = ndjson({"frame": "ping", "v": 1, "ts_ms": time.time_ns() // 1_000_000})
        seq = await expect_object(client, replies, ping)
        now = time.time_ns() // 1_000_000
        challenge = ndjson({
            "frame": "challenge", "v": 1, "challenge_id": "c6-live-proof", "nonce": "0x" + "01" * 32,
            "ts_ms": now, "expires_ms": now + 60_000, "ttl_ms": 60_000, "kind": "tool_call",
            "host_claimed_tier": "T2", "summary_lines": ["BLE framing proof only", "No approval or UART forwarding"],
            "action_hash": "0x" + "02" * 32, "confirm_code": None, "eip3009": None,
        })
        require(len(challenge) > 120, "Challenge must span multiple writes")
        seq = await expect_object(client, replies, challenge, seq + 1)
        # Exercise maximum legal single ATT write payload when negotiated MTU > 23 (e.g., 248 bytes at MTU 251).
        large_chunk = min(max(mtu - 3, 20), 248)
        if large_chunk > 20:
            large_write_frame = b'{"pad":"' + b'm' * (large_chunk - 11) + b'"}\n'
            require(len(large_write_frame) == large_chunk, "Large ATT write fixture size mismatch")
            seq = await expect_object(client, replies, large_write_frame, seq + 1, chunk_size=large_chunk)
        # Exact wire boundary, then one-byte overflow and a much larger line.
        limit_frame = b'{"pad":"' + b'x' * (MAX_FRAME_BYTES - 11) + b'"}\n'
        require(len(limit_frame) == MAX_FRAME_BYTES, "Boundary fixture is incorrect")
        seq = await expect_object(client, replies, limit_frame, seq + 1, chunk_size=large_chunk)
        await expect_error(client, replies, limit_frame[:-2] + b'x}\n', "frame_exceeds_4096_bytes")
        await expect_error(client, replies, ndjson({"pad": "x" * 5000}), "frame_exceeds_4096_bytes")
        seq = await expect_object(client, replies, ping, seq + 1)
        await expect_error(client, replies, b'[]\n', "invalid_utf8_object_framing")
        await expect_error(client, replies, b'{\xff}\n', "invalid_utf8_object_framing")
        seq = await expect_object(client, replies, ping[:-1] + b'\r\n', seq + 1, response=False)
        # Leave a partial line behind, then verify disconnect resets it.
        await write(client, b'{"stale_client_partial":')
        require(replies.queue.empty() and not replies.partial, "Unexpected pending response before disconnect")
        print("PASS partial frame left unterminated for disconnect-reset proof", flush=True)
    print("DISCONNECTED first client", flush=True)

    again = await find_bridge(device.address)
    print("PASS advertising resumed after disconnect", flush=True)
    async with BleakClient(again, timeout=20.0) as client:
        tx_after_disconnect = await client.read_gatt_char(TX)
        require(len(tx_after_disconnect) == 0, f"Expected cleared TX value after disconnect, got {tx_after_disconnect!r}")
        print("PASS TX characteristic cleared across disconnect", flush=True)
        replies, _ = await inspect(client)
        seq = await expect_object(client, replies, ping, seq + 1)
        # Leave overflow discard state pending; the next client must start clean.
        await write(client, b'x' * (MAX_FRAME_BYTES + 1), chunk_size=large_chunk)
        require(replies.queue.empty() and not replies.partial, "Overflow must wait for LF before reporting")
        print("PASS unterminated overflow left for disconnect-reset proof", flush=True)
    third = await find_bridge(device.address)
    async with BleakClient(third, timeout=20.0) as client:
        replies, _ = await inspect(client)
        await expect_object(client, replies, ping, seq + 1)
    await find_bridge(device.address)
    print("PASS live scan, GATT discovery, banner, pre-CCCD write, max-MTU write, ping/challenge, exact boundary, overflow/recovery, invalid input, both write modes, TX clear, and three consecutive connections", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--address", help="Optional BLE address; still requires a fresh SIGNET-BLE advertisement")
    args = parser.parse_args()
    asyncio.run(verify(args.address))


if __name__ == "__main__":
    main()
