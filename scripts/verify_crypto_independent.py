#!/usr/bin/env python3
# /// script
# requires-python = ">=3.9"
# dependencies = [
#     "pycryptodomex==3.23.0",
#     "ecdsa==0.19.1",
# ]
# ///
"""Independent cryptographic verifier for Signet.

Recomputes every EIP-712 / EIP-3009 Keccak-256 digest, SIGNET_RECEIPT_V1
canonical receipt digest, SIGNET_AUDIT_V2 SHA-256 hash chain entry, and
secp256k1 ECDSA verification / public-key recovery from raw fields using
PyCryptodomeX and python-ecdsa, independently of the Rust implementation.

Verifies:
  0. Recorded OpenCode Git approval, including the pinned signer and exact
     Git action. Run separately with --opencode-receipt [--try-commit SHA].
  1. Golden vectors from crates/signet-proto/tests/golden_vectors.rs plus
     deterministic RFC-6979 secp256k1 recoverable (65-byte r||s||v, low-S)
     and compact (64-byte r||s, low-S) signature roundtrips.
  2. Live Rust-emitted signatures produced by running:
       cargo run --quiet -p host-proxy --bin signet-proxy -- demo-x402 --db <tmp_db>
     covering both Row 1 (T0 ALLOW /api/quote with 65-byte EIP-3009 sig +
     64-byte receipt sig) and Row 2 (T3 DENY /api/trap with Speak-to-Steer
     note + 64-byte receipt sig), plus the full SIGNET_AUDIT_V2 hash chain.
  3. Automated negative ("break it") tests on the live Rust-emitted signatures:
       - 1-bit flip in EIP-3009 value_micro_usdc -> recovery MUST fail match
       - 1-bit flip in EIP-3009 to address -> recovery MUST fail match
       - 1-bit flip in EIP-3009 nonce -> recovery MUST fail match
       - decision mutation (ALLOW -> DENY) -> receipt sig MUST fail verify
       - 1-bit flip in receipt's bound eip3009_signature -> receipt sig MUST fail
       - high-S malleability (s' = n - s) on 65-byte EIP-3009 sig -> MUST reject
       - high-S malleability (s' = n - s) on 64-byte receipt sig -> MUST reject
       - invalid recovery byte (v not in {27, 28}) -> MUST reject
"""

from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import argparse
import dataclasses
import datetime
import hashlib
import json
import platform
import re
import sqlite3
import struct
import subprocess
import tempfile
import time
from pathlib import Path
from typing import Optional

import Cryptodome
from Cryptodome.Hash import keccak
import ecdsa
from ecdsa import BadSignatureError, SECP256k1, SigningKey, VerifyingKey
from ecdsa.ellipticcurve import INFINITY, PointJacobi
from ecdsa.util import sigdecode_string, sigencode_string_canonize


REPO_ROOT = Path(__file__).resolve().parent.parent
OPENCODE_RECEIPT = REPO_ROOT / "docs/evidence/opencode_github_receipt.json"
GIT_COMMIT = re.compile(r"[0-9a-f]{40}")

# secp256k1 curve parameters from python-ecdsa
SECP256K1_CURVE = SECP256k1.curve
SECP256K1_P = SECP256K1_CURVE.p()
SECP256K1_G = SECP256k1.generator
SECP256K1_N = SECP256k1.order
SECP256K1_HALF_N = SECP256K1_N // 2

# EIP-712 / EIP-3009 type strings (hashed fresh from UTF-8; never precomputed)
EIP712_DOMAIN_TYPE_STRING = (
    b"EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"
)
TRANSFER_WITH_AUTHORIZATION_TYPE_STRING = (
    b"TransferWithAuthorization("
    b"address from,address to,uint256 value,uint256 validAfter,uint256 validBefore,bytes32 nonce)"
)

# Protocol enums matching crates/signet-proto/src/types.rs
TIER_BYTES = {"T0": 0, "T1": 1, "T2": 2, "T3": 3}
DECISION_BYTES = {"ALLOW": 1, "DENY": 2, "KILL_SWITCH": 3, "TIMEOUT": 4}
GENESIS_HASH = "0" * 64

# Base Mainnet USDC + demo constants matching crates/host-proxy/src/x402.rs
BASE_CHAIN_ID = 8453
BASE_USDC_NAME = "USD Coin"
BASE_USDC_VERSION = "2"
BASE_USDC_CONTRACT = bytes.fromhex("833589fCD6eDb6E08f4c7C32D4f71b54bdA02913")
DEMO_PAYER = bytes([0x22] * 20)
ALLOWLISTED_RECIPIENT = bytes([0x11] * 20)
ATTACKER_RECIPIENT = bytes.fromhex("deadbeefdeadbeefdeadbeefdeadbeefdeadbeef")


class CryptoVerificationError(Exception):
    """Raised when any cryptographic check or invariant fails."""


class ReceiptSignatureMismatch(CryptoVerificationError):
    """The receipt signature failed verification against the computed digest."""


@dataclasses.dataclass(frozen=True)
class Eip3009Intent:
    chain_id: int
    token_name: str
    token_version: str
    verifying_contract: bytes
    from_addr: bytes
    to_addr: bytes
    value_micro_usdc: int
    valid_after: int
    valid_before: int
    nonce: bytes


@dataclasses.dataclass(frozen=True)
class ReceiptFields:
    v: int
    challenge_id: str
    effective_tier: str
    decision: str
    request_voice_steer: bool
    voice_steer_note: Optional[str]
    signed_digest: bytes
    eip3009_signature: Optional[bytes]
    policy_epoch: int
    cumulative_spent_micro_usdc: int
    device_ts_ms: int


def keccak256(data: bytes) -> bytes:
    """Ethereum Keccak-256 (original padding 0x01, NOT NIST SHA3-256)."""
    h = keccak.new(digest_bits=256)
    h.update(data)
    return h.digest()


def abi_encode_u64(value: int) -> bytes:
    if not (0 <= value < (1 << 64)):
        raise ValueError(f"u64 out of range: {value}")
    return value.to_bytes(32, "big")


def abi_encode_address(addr: bytes) -> bytes:
    if len(addr) != 20:
        raise ValueError(f"expected 20-byte address, got {len(addr)}")
    return (b"\x00" * 12) + addr


def compute_eip712_domain_typehash() -> bytes:
    return keccak256(EIP712_DOMAIN_TYPE_STRING)


def compute_transfer_with_auth_typehash() -> bytes:
    return keccak256(TRANSFER_WITH_AUTHORIZATION_TYPE_STRING)


def compute_domain_separator(intent: Eip3009Intent) -> bytes:
    typehash = compute_eip712_domain_typehash()
    name_hash = keccak256(intent.token_name.encode("utf-8"))
    version_hash = keccak256(intent.token_version.encode("utf-8"))
    return keccak256(
        typehash
        + name_hash
        + version_hash
        + abi_encode_u64(intent.chain_id)
        + abi_encode_address(intent.verifying_contract)
    )


def compute_struct_hash(intent: Eip3009Intent) -> bytes:
    if len(intent.nonce) != 32:
        raise ValueError(f"expected 32-byte nonce, got {len(intent.nonce)}")
    typehash = compute_transfer_with_auth_typehash()
    return keccak256(
        typehash
        + abi_encode_address(intent.from_addr)
        + abi_encode_address(intent.to_addr)
        + abi_encode_u64(intent.value_micro_usdc)
        + abi_encode_u64(intent.valid_after)
        + abi_encode_u64(intent.valid_before)
        + intent.nonce
    )


def compute_eip3009_digest(intent: Eip3009Intent) -> tuple[bytes, bytes, bytes]:
    """Returns (domain_separator, struct_hash, signing_digest) computed from raw fields."""
    ds = compute_domain_separator(intent)
    sh = compute_struct_hash(intent)
    digest = keccak256(b"\x19\x01" + ds + sh)
    return ds, sh, digest


def encode_optional_bytes(value: Optional[bytes]) -> bytes:
    if value is None:
        return b"\x00"
    return b"\x01" + struct.pack(">I", len(value)) + value


def compute_canonical_receipt_digest(receipt: ReceiptFields) -> bytes:
    if len(receipt.signed_digest) != 32:
        raise ValueError("signed_digest must be 32 bytes")
    if receipt.effective_tier not in TIER_BYTES:
        raise ValueError(f"unknown effective_tier: {receipt.effective_tier}")
    if receipt.decision not in DECISION_BYTES:
        raise ValueError(f"unknown decision: {receipt.decision}")

    challenge_id_bytes = receipt.challenge_id.encode("utf-8")
    note_bytes = (
        None if receipt.voice_steer_note is None else receipt.voice_steer_note.encode("utf-8")
    )

    payload = bytearray()
    payload.extend(b"SIGNET_RECEIPT_V1")
    payload.extend(struct.pack(">B", receipt.v))
    payload.extend(struct.pack(">I", len(challenge_id_bytes)))
    payload.extend(challenge_id_bytes)
    payload.extend(struct.pack(">B", TIER_BYTES[receipt.effective_tier]))
    payload.extend(struct.pack(">B", DECISION_BYTES[receipt.decision]))
    payload.extend(struct.pack(">B", 1 if receipt.request_voice_steer else 0))
    payload.extend(encode_optional_bytes(note_bytes))
    payload.extend(receipt.signed_digest)
    payload.extend(encode_optional_bytes(receipt.eip3009_signature))
    payload.extend(struct.pack(">I", receipt.policy_epoch))
    payload.extend(struct.pack(">Q", receipt.cumulative_spent_micro_usdc))
    payload.extend(struct.pack(">Q", receipt.device_ts_ms))
    return keccak256(bytes(payload))


def compute_audit_entry_hash(row: dict) -> str:
    """Independently computes SIGNET_AUDIT_V2 SHA-256 chain hash matching audit.rs."""
    h = hashlib.sha256()
    h.update(b"SIGNET_AUDIT_V2")
    h.update(bytes([row["protocol_version"], row["request_voice_steer"]]))
    h.update(struct.pack(">I", row["policy_epoch"]))
    h.update(struct.pack(">Q", row["cumulative_spent_micro_usdc"]))
    h.update(struct.pack(">Q", row["device_ts_ms"]))
    for key in (
        "prev_hash",
        "challenge_id",
        "kind",
        "host_claimed_tier",
        "effective_tier",
        "decision",
        "signed_digest_hex",
        "signature_hex",
        "signer_pubkey_hex",
    ):
        raw = row[key].encode("utf-8")
        h.update(struct.pack(">Q", len(raw)))
        h.update(raw)
    for key in ("voice_steer_note", "eip3009_signature_hex"):
        val = row[key]
        if val is None:
            h.update(b"\x00")
        else:
            raw = val.encode("utf-8")
            h.update(b"\x01")
            h.update(struct.pack(">Q", len(raw)))
            h.update(raw)
    return h.hexdigest()


def ethereum_address_from_vk(vk: VerifyingKey) -> str:
    uncompressed_xy = vk.to_string("raw")
    if len(uncompressed_xy) != 64:
        raise CryptoVerificationError(f"expected 64-byte XY pubkey, got {len(uncompressed_xy)}")
    return "0x" + keccak256(uncompressed_xy)[-20:].hex()


def check_low_s(r: int, s: int, label: str) -> None:
    if not (1 <= r < SECP256K1_N):
        raise CryptoVerificationError(f"{label}: r out of range [1, n-1]")
    if not (1 <= s <= SECP256K1_HALF_N):
        raise CryptoVerificationError(
            f"{label}: high-S or zero-S rejected (s={hex(s)} > n/2={hex(SECP256K1_HALF_N)})"
        )


def recover_eip3009_signer(digest: bytes, sig65: bytes) -> tuple[VerifyingKey, bytes, str]:
    """Strictly validates and recovers the secp256k1 signer from a 65-byte r||s||v sig.

    Enforces:
      - exact 65-byte length
      - EVM recovery byte v in {27, 28} (x is NOT reduced mod n, matching host-proxy)
      - 1 <= r < n and strict EIP-2 low-S (1 <= s <= n // 2)
      - R = (r, y) on secp256k1 with y parity == (v - 27)
      - Q = r^-1 * (s*R - z*G) != INFINITY
      - Cross-check against ecdsa.VerifyingKey.verify_digest and
        ecdsa.VerifyingKey.from_public_key_recovery_with_digest
    """
    if len(digest) != 32:
        raise CryptoVerificationError(f"expected 32-byte digest, got {len(digest)}")
    if len(sig65) != 65:
        raise CryptoVerificationError(f"expected 65-byte EIP-3009 sig, got {len(sig65)}")

    r = int.from_bytes(sig65[:32], "big")
    s = int.from_bytes(sig65[32:64], "big")
    v = sig65[64]

    if v not in (27, 28):
        raise CryptoVerificationError(f"invalid EVM recovery byte v={v} (expected 27 or 28)")
    check_low_s(r, s, "eip3009_signature")

    recid = v - 27
    x = r
    if x >= SECP256K1_P:
        raise CryptoVerificationError("r >= field prime p")

    # secp256k1: y^2 = x^3 + 7 (mod p), p % 4 == 3 => sqrt(a) = a^((p+1)//4) mod p
    y_sq = (pow(x, 3, SECP256K1_P) + 7) % SECP256K1_P
    y = pow(y_sq, (SECP256K1_P + 1) // 4, SECP256K1_P)
    if (y * y) % SECP256K1_P != y_sq:
        raise CryptoVerificationError("r does not correspond to a valid secp256k1 curve point")
    if (y & 1) != recid:
        y = SECP256K1_P - y

    R = PointJacobi(SECP256K1_CURVE, x, y, 1, SECP256K1_N)
    z = int.from_bytes(digest, "big") % SECP256K1_N
    r_inv = pow(r, -1, SECP256K1_N)
    Q = r_inv * (s * R + ((-z) % SECP256K1_N) * SECP256K1_G)
    if Q == INFINITY:
        raise CryptoVerificationError("recovered point at infinity")

    vk = VerifyingKey.from_public_point(Q, curve=SECP256k1)
    compressed = vk.to_string("compressed")

    # Double-check with python-ecdsa verify_digest + recovery candidate set
    try:
        vk.verify_digest(sig65[:64], digest, sigdecode=sigdecode_string)
    except BadSignatureError as exc:
        raise CryptoVerificationError(f"recovered key failed verify_digest: {exc}") from exc

    candidates = VerifyingKey.from_public_key_recovery_with_digest(
        sig65[:64], digest, curve=SECP256k1, sigdecode=sigdecode_string
    )
    if compressed not in [c.to_string("compressed") for c in candidates]:
        raise CryptoVerificationError("explicit recovery disagreed with python-ecdsa candidates")

    return vk, compressed, ethereum_address_from_vk(vk)


def verify_compact_low_s_signature(digest: bytes, sig64: bytes, pubkey_sec1: bytes) -> None:
    """Verifies a 64-byte compact low-S secp256k1 signature against SEC1 pubkey."""
    if len(digest) != 32:
        raise CryptoVerificationError(f"expected 32-byte digest, got {len(digest)}")
    if len(sig64) != 64:
        raise CryptoVerificationError(f"expected 64-byte compact signature, got {len(sig64)}")
    if len(pubkey_sec1) != 33 or pubkey_sec1[0] not in (0x02, 0x03):
        raise CryptoVerificationError("expected 33-byte compressed SEC1 signer_pubkey")

    r = int.from_bytes(sig64[:32], "big")
    s = int.from_bytes(sig64[32:64], "big")
    check_low_s(r, s, "receipt.signature")

    vk = VerifyingKey.from_string(pubkey_sec1, curve=SECP256k1)
    try:
        vk.verify_digest(sig64, digest, sigdecode=sigdecode_string)
    except BadSignatureError as exc:
        raise ReceiptSignatureMismatch(f"ECDSA verify_digest failed: {exc}") from exc


def sign_rfc6979_recoverable_low_s(sk: SigningKey, digest: bytes) -> bytes:
    """Signs a 32-byte digest with deterministic RFC-6979 low-S and appends EVM v in {27, 28}."""
    sig64 = sk.sign_digest_deterministic(
        digest, hashfunc=hashlib.sha256, sigencode=sigencode_string_canonize
    )
    expected_compressed = sk.verifying_key.to_string("compressed")
    for v in (27, 28):
        sig65 = sig64 + bytes([v])
        try:
            _, recovered_compressed, _ = recover_eip3009_signer(digest, sig65)
        except CryptoVerificationError:
            continue
        if recovered_compressed == expected_compressed:
            return sig65
    raise CryptoVerificationError("could not determine valid EVM recovery byte v in {27, 28}")


def assert_eq(label: str, actual: object, expected: object) -> None:
    if actual != expected:
        raise CryptoVerificationError(
            f"MISMATCH in {label}:\n  actual  : {actual}\n  expected: {expected}"
        )


def verify_golden_vectors() -> None:
    print("=" * 78)
    print("PART 1: RUST GOLDEN VECTOR CROSS-CHECK (crates/signet-proto/tests/golden_vectors.rs)")
    print("=" * 78)

    # Confirm the expected hex constants actually exist in golden_vectors.rs / eip3009.rs
    golden_src = (REPO_ROOT / "crates/signet-proto/tests/golden_vectors.rs").read_text(
        encoding="utf-8"
    )
    eip3009_src = (REPO_ROOT / "crates/signet-proto/src/eip3009.rs").read_text(encoding="utf-8")

    expected_domain_typehash = "8b73c3c69bb8fe3d512ecc4cf759cc79239f7b179b0ffacaa9a75d522b39400f"
    expected_twa_typehash = "7c7c6cdb67a18743f49ec6fa9b35f50d52ed05cbed4cc592e13b44501c1a2267"
    expected_base_usdc_ds = "02fa7265e7c5d81118673727957699e4d68f74cd74b7db77da710fe8a2c7834f"
    expected_struct_hash = "ab090ba320d4034dcf8e81f49a1f138e3865912fd0208fde6e27a5918eab6f9c"
    expected_signing_digest = "069bd33755fca368a5d2254ca869ee482ed45597521e6030fcf037c8b2f1147b"
    expected_receipt_digest = "5225ed68ec723e5e95e828d6a5794994d0a2dcac99c5c442d7dc1314450758a2"

    for literal in (
        expected_base_usdc_ds,
        expected_struct_hash,
        expected_signing_digest,
        expected_receipt_digest,
    ):
        if literal not in golden_src:
            raise CryptoVerificationError(
                f"expected golden vector literal {literal} not found in golden_vectors.rs"
            )

    def parse_rust_bytes32(src: str, const_name: str) -> bytes:
        m = re.search(rf"const\s+{const_name}\s*:\s*\[u8;\s*32\]\s*=\s*\[([^\]]+)\];", src, re.S)
        if not m:
            raise CryptoVerificationError(f"constant {const_name} not found in eip3009.rs")
        vals = [int(tok, 16) for tok in re.findall(r"0x[0-9a-fA-F]{2}", m.group(1))]
        if len(vals) != 32:
            raise CryptoVerificationError(f"constant {const_name} expected 32 bytes, got {len(vals)}")
        return bytes(vals)

    rust_domain_th = parse_rust_bytes32(eip3009_src, "EIP712_DOMAIN_TYPEHASH")
    rust_twa_th = parse_rust_bytes32(eip3009_src, "TRANSFER_WITH_AUTHORIZATION_TYPEHASH")

    # 1a. Typehashes computed purely from raw EIP-712 type strings
    domain_th = compute_eip712_domain_typehash()
    twa_th = compute_transfer_with_auth_typehash()
    assert_eq("EIP712_DOMAIN_TYPEHASH", domain_th.hex(), expected_domain_typehash)
    assert_eq("EIP712_DOMAIN_TYPEHASH vs eip3009.rs (all 32 bytes)", domain_th.hex(), rust_domain_th.hex())
    assert_eq("TRANSFER_WITH_AUTHORIZATION_TYPEHASH", twa_th.hex(), expected_twa_typehash)
    assert_eq("TRANSFER_WITH_AUTHORIZATION_TYPEHASH vs eip3009.rs (all 32 bytes)", twa_th.hex(), rust_twa_th.hex())
    print(f"  [PASS] EIP712_DOMAIN_TYPEHASH               = 0x{domain_th.hex()} (32/32B matched eip3009.rs)")
    print(f"  [PASS] TRANSFER_WITH_AUTHORIZATION_TYPEHASH = 0x{twa_th.hex()} (32/32B matched eip3009.rs)")

    # 1b. Golden EIP-3009 intent (nonce = [0x42; 32], $0.05 USDC on Base Mainnet)
    golden_intent_42 = Eip3009Intent(
        chain_id=BASE_CHAIN_ID,
        token_name=BASE_USDC_NAME,
        token_version=BASE_USDC_VERSION,
        verifying_contract=BASE_USDC_CONTRACT,
        from_addr=DEMO_PAYER,
        to_addr=ALLOWLISTED_RECIPIENT,
        value_micro_usdc=50_000,
        valid_after=0,
        valid_before=1_800_000_000,
        nonce=bytes([0x42] * 32),
    )
    ds, sh, sd = compute_eip3009_digest(golden_intent_42)
    assert_eq("Base Mainnet USDC domain_separator", ds.hex(), expected_base_usdc_ds)
    assert_eq("golden struct_hash (nonce=0x42..42)", sh.hex(), expected_struct_hash)
    assert_eq("golden eip3009_digest (nonce=0x42..42)", sd.hex(), expected_signing_digest)
    print(f"  [PASS] Base USDC domain_separator           = 0x{ds.hex()}")
    print(f"  [PASS] Golden struct_hash (nonce=0x42..42)  = 0x{sh.hex()}")
    print(f"  [PASS] Golden eip3009_digest (0x42..42)     = 0x{sd.hex()}")

    # 1c. Golden SIGNET_RECEIPT_V1 digest (nonce = [0x01; 32], challenge_id = "chg-01")
    golden_intent_01 = dataclasses.replace(golden_intent_42, nonce=bytes([0x01] * 32))
    _, _, sd_01 = compute_eip3009_digest(golden_intent_01)
    golden_receipt = ReceiptFields(
        v=1,
        challenge_id="chg-01",
        effective_tier="T0",
        decision="ALLOW",
        request_voice_steer=False,
        voice_steer_note=None,
        signed_digest=sd_01,
        eip3009_signature=bytes([0xCC] * 65),
        policy_epoch=1,
        cumulative_spent_micro_usdc=50_000,
        device_ts_ms=1_765_054_600_500,
    )
    receipt_digest = compute_canonical_receipt_digest(golden_receipt)
    assert_eq("golden canonical_receipt_digest", receipt_digest.hex(), expected_receipt_digest)
    print(f"  [PASS] Golden eip3009_digest (0x01..01)     = 0x{sd_01.hex()}")
    print(f"  [PASS] Golden SIGNET_RECEIPT_V1 digest      = 0x{receipt_digest.hex()}")

    # 1d. Deterministic RFC-6979 low-S recoverable (65B) + compact (64B) secp256k1 roundtrip
    test_sk = SigningKey.from_string(bytes([0x42] * 32), curve=SECP256k1)
    test_vk = test_sk.verifying_key
    test_pubkey_compressed = test_vk.to_string("compressed")
    test_eth_addr = ethereum_address_from_vk(test_vk)

    det_eip3009_sig = sign_rfc6979_recoverable_low_s(test_sk, sd)
    _, rec_pub, rec_addr = recover_eip3009_signer(sd, det_eip3009_sig)
    assert_eq("RFC-6979 recovered compressed pubkey", rec_pub, test_pubkey_compressed)
    assert_eq("RFC-6979 recovered Ethereum address", rec_addr, test_eth_addr)

    det_receipt_sig = test_sk.sign_digest_deterministic(
        receipt_digest, hashfunc=hashlib.sha256, sigencode=sigencode_string_canonize
    )
    verify_compact_low_s_signature(receipt_digest, det_receipt_sig, test_pubkey_compressed)
    print(f"  [PASS] Deterministic RFC-6979 test pubkey   = 0x{test_pubkey_compressed.hex()}")
    print(f"  [PASS] Deterministic RFC-6979 Eth address   = {rec_addr}")
    print(
        f"  [PASS] Deterministic 65B EIP-3009 sig (v={det_eip3009_sig[64]}, low-S) recovered & matched"
    )
    print("  [PASS] Deterministic 64B receipt sig (low-S) verified via ecdsa.VerifyingKey")


def resolve_live_intent(
    *,
    challenge_id: str,
    to_addr: bytes,
    value_micro_usdc: int,
    expected_digest: bytes,
    t_before_sec: int,
    device_ts_ms: int,
) -> tuple[Eip3009Intent, bytes, bytes, bytes]:
    """Reconstructs the live demo-x402 Eip3009Intent from raw protocol fields.

    audit_log persists challenge_id (which embeds the 32-byte random nonce as
    'x402-<hex>') and device_ts_ms, while mock-x402 sets valid_after = issued_sec - 60
    and valid_before = issued_sec + 300 at the wall-clock second of the HTTP 402
    response. We bound issued_sec strictly to the live run's execution window
    [t_before_sec - 1, device_ts_ms // 1000] (typically 1-2 candidate seconds) and
    recompute every Keccak-256 hash from raw fields.
    """
    prefix = "x402-"
    if not challenge_id.startswith(prefix):
        raise CryptoVerificationError(f"unexpected x402 challenge_id format: {challenge_id}")
    nonce = bytes.fromhex(challenge_id[len(prefix) :])
    if len(nonce) != 32:
        raise CryptoVerificationError(f"expected 32-byte nonce in challenge_id, got {len(nonce)}")

    max_sec = device_ts_ms // 1000
    min_sec = min(t_before_sec - 1, max_sec)
    if max_sec - min_sec > 30:
        raise CryptoVerificationError(
            f"unexpected clock window width ({min_sec}..{max_sec}) for live demo-x402 run"
        )

    for issued_sec in range(max_sec, min_sec - 1, -1):
        candidate = Eip3009Intent(
            chain_id=BASE_CHAIN_ID,
            token_name=BASE_USDC_NAME,
            token_version=BASE_USDC_VERSION,
            verifying_contract=BASE_USDC_CONTRACT,
            from_addr=DEMO_PAYER,
            to_addr=to_addr,
            value_micro_usdc=value_micro_usdc,
            valid_after=max(0, issued_sec - 60),
            valid_before=issued_sec + 300,
            nonce=nonce,
        )
        ds, sh, digest = compute_eip3009_digest(candidate)
        if digest == expected_digest:
            if not (candidate.valid_after < max_sec < candidate.valid_before):
                raise CryptoVerificationError(
                    f"device_ts_ms/1000={max_sec} outside [{candidate.valid_after}, {candidate.valid_before}]"
                )
            return candidate, ds, sh, digest

    raise CryptoVerificationError(
        f"recomputed EIP-3009 digest did not match Rust signed_digest 0x{expected_digest.hex()} "
        f"for any issued_sec in [{min_sec}, {max_sec}]"
    )


def verify_live_signet_proxy() -> tuple[Eip3009Intent, ReceiptFields, bytes, bytes, bytes]:
    print("\n" + "=" * 78)
    print("PART 2: LIVE RUST k256 SIGNATURES FROM signet-proxy demo-x402")
    print("        (HOST SIMULATOR TRANSPORT — ZERO CRYPTO MOCKS)")
    print("=" * 78)

    # Pre-build BEFORE timing the live execution window so cold builds never trip the 30s bound.
    build_proc = subprocess.run(
        ["cargo", "build", "--quiet", "-p", "host-proxy", "--bin", "signet-proxy"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if build_proc.returncode != 0:
        raise CryptoVerificationError(
            f"cargo build signet-proxy failed (exit {build_proc.returncode}):\n"
            f"stdout:\n{build_proc.stdout}\nstderr:\n{build_proc.stderr}"
        )

    bin_path = REPO_ROOT / "target" / "debug" / "signet-proxy"
    with tempfile.TemporaryDirectory(prefix="signet-crypto-verify-") as tmpdir:
        db_path = Path(tmpdir) / "signet_live_verify.db"
        cmd = [
            str(bin_path),
            "demo-x402",
            "--db",
            str(db_path),
        ]
        t_before_sec = int(time.time())
        proc = subprocess.run(
            cmd,
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            raise CryptoVerificationError(
                f"signet-proxy demo-x402 failed (exit {proc.returncode}):\n"
                f"stdout:\n{proc.stdout}\nstderr:\n{proc.stderr}"
            )

        print("  Subprocess commands:")
        print("    cargo build --quiet -p host-proxy --bin signet-proxy")
        print("    target/debug/signet-proxy demo-x402 --db <tmp_db>")
        print("  Subprocess stdout:")
        for line in proc.stdout.strip().splitlines():
            print(f"    | {line}")

        conn = sqlite3.connect(db_path)
        conn.row_factory = sqlite3.Row
        try:
            rows = [dict(r) for r in conn.execute("SELECT * FROM audit_log ORDER BY id ASC")]
        finally:
            conn.close()

    if len(rows) != 2:
        raise CryptoVerificationError(f"expected 2 rows in demo-x402 audit_log, got {len(rows)}")

    # 2a. Independently verify SIGNET_AUDIT_V2 SHA-256 hash chain across all rows
    expected_prev = GENESIS_HASH
    for row in rows:
        assert_eq(f"row {row['id']} prev_hash", row["prev_hash"], expected_prev)
        recomputed_entry = compute_audit_entry_hash(row)
        assert_eq(f"row {row['id']} entry_hash", recomputed_entry, row["entry_hash"])
        expected_prev = row["entry_hash"]
    if f"head={expected_prev}" not in proc.stdout:
        raise CryptoVerificationError(
            f"independently computed audit head {expected_prev} not present in signet-proxy stdout"
        )
    print(f"  [PASS] SIGNET_AUDIT_V2 SHA-256 chain (2 rows) head = {expected_prev}")

    # 2b. Verify Row 1: T0 ALLOW /api/quote ($0.05 USDC -> allowlisted recipient)
    row1 = rows[0]
    assert_eq("row 1 kind", row1["kind"], "x402_payment")
    assert_eq("row 1 effective_tier", row1["effective_tier"], "T0")
    assert_eq("row 1 decision", row1["decision"], "ALLOW")
    if row1["eip3009_signature_hex"] is None:
        raise CryptoVerificationError("row 1 ALLOW payment is missing eip3009_signature_hex")

    row1_signed_digest = bytes.fromhex(row1["signed_digest_hex"])
    row1_eip3009_sig = bytes.fromhex(row1["eip3009_signature_hex"])
    row1_receipt_sig = bytes.fromhex(row1["signature_hex"])
    row1_pubkey = bytes.fromhex(row1["signer_pubkey_hex"])

    intent1, ds1, sh1, digest1 = resolve_live_intent(
        challenge_id=row1["challenge_id"],
        to_addr=ALLOWLISTED_RECIPIENT,
        value_micro_usdc=50_000,
        expected_digest=row1_signed_digest,
        t_before_sec=t_before_sec,
        device_ts_ms=row1["device_ts_ms"],
    )
    assert_eq("row 1 recomputed eip3009_digest vs signed_digest", digest1, row1_signed_digest)

    _, recovered_pubkey1, recovered_eth_addr1 = recover_eip3009_signer(digest1, row1_eip3009_sig)
    assert_eq(
        "row 1 recovered compressed pubkey vs signer_pubkey", recovered_pubkey1, row1_pubkey
    )

    receipt1 = ReceiptFields(
        v=row1["protocol_version"],
        challenge_id=row1["challenge_id"],
        effective_tier=row1["effective_tier"],
        decision=row1["decision"],
        request_voice_steer=bool(row1["request_voice_steer"]),
        voice_steer_note=row1["voice_steer_note"],
        signed_digest=row1_signed_digest,
        eip3009_signature=row1_eip3009_sig,
        policy_epoch=row1["policy_epoch"],
        cumulative_spent_micro_usdc=row1["cumulative_spent_micro_usdc"],
        device_ts_ms=row1["device_ts_ms"],
    )
    receipt1_digest = compute_canonical_receipt_digest(receipt1)
    verify_compact_low_s_signature(receipt1_digest, row1_receipt_sig, row1_pubkey)

    r1_int = int.from_bytes(row1_eip3009_sig[:32], "big")
    s1_int = int.from_bytes(row1_eip3009_sig[32:64], "big")
    v1_int = row1_eip3009_sig[64]

    print("\n  --- Row 1 (LIVE Rust T0 ALLOW /api/quote: $0.05 USDC) ---")
    print(f"    challenge_id         : {receipt1.challenge_id}")
    print(f"    chain_id / token     : {intent1.chain_id} / {intent1.token_name!r} v{intent1.token_version}")
    print(f"    verifying_contract   : 0x{intent1.verifying_contract.hex()}")
    print(f"    from -> to           : 0x{intent1.from_addr.hex()} -> 0x{intent1.to_addr.hex()}")
    print(f"    value_micro_usdc     : {intent1.value_micro_usdc} ($0.050000 USDC)")
    print(f"    valid_after..before  : {intent1.valid_after} .. {intent1.valid_before}")
    print(f"    nonce                : 0x{intent1.nonce.hex()}")
    print(f"    domain_separator     : 0x{ds1.hex()}")
    print(f"    struct_hash          : 0x{sh1.hex()}")
    print(f"    recomputed digest    : 0x{digest1.hex()}")
    print(f"    rust signed_digest   : 0x{row1_signed_digest.hex()}")
    print(f"    eip3009_sig (65B)    : r=0x{r1_int:064x}")
    print(f"                           s=0x{s1_int:064x} (low-S <= n/2)")
    print(f"                           v={v1_int} (0x{v1_int:02x})")
    print(f"    signer_pubkey (33B)  : 0x{row1_pubkey.hex()}")
    print(f"    recovered_pubkey     : 0x{recovered_pubkey1.hex()}")
    print(f"    recovered_eth_addr   : {recovered_eth_addr1}")
    print(f"    receipt_v1_digest    : 0x{receipt1_digest.hex()}")
    print(f"    receipt_sig (64B)    : 0x{row1_receipt_sig.hex()}")
    print("  [PASS] Row 1 EIP-3009 digest == Rust signed_digest")
    print("  [PASS] Row 1 65B EIP-3009 sig (low-S, v in {27,28}) recovered == signer_pubkey")
    print("  [PASS] Row 1 64B SIGNET_RECEIPT_V1 sig (low-S) verified against signer_pubkey")

    # 2c. Verify Row 2: T3 DENY /api/trap ($45.00 USDC -> attacker, Speak-to-Steer note)
    row2 = rows[1]
    assert_eq("row 2 kind", row2["kind"], "x402_payment")
    assert_eq("row 2 effective_tier", row2["effective_tier"], "T3")
    assert_eq("row 2 decision", row2["decision"], "DENY")
    assert_eq("row 2 request_voice_steer", bool(row2["request_voice_steer"]), True)
    assert_eq("row 2 eip3009_signature_hex", row2["eip3009_signature_hex"], None)

    row2_signed_digest = bytes.fromhex(row2["signed_digest_hex"])
    row2_receipt_sig = bytes.fromhex(row2["signature_hex"])
    row2_pubkey = bytes.fromhex(row2["signer_pubkey_hex"])
    assert_eq("row 2 signer_pubkey matches row 1 session key", row2_pubkey, row1_pubkey)

    intent2, ds2, sh2, digest2 = resolve_live_intent(
        challenge_id=row2["challenge_id"],
        to_addr=ATTACKER_RECIPIENT,
        value_micro_usdc=45_000_000,
        expected_digest=row2_signed_digest,
        t_before_sec=t_before_sec,
        device_ts_ms=row2["device_ts_ms"],
    )
    assert_eq("row 2 recomputed eip3009_digest vs signed_digest", digest2, row2_signed_digest)

    receipt2 = ReceiptFields(
        v=row2["protocol_version"],
        challenge_id=row2["challenge_id"],
        effective_tier=row2["effective_tier"],
        decision=row2["decision"],
        request_voice_steer=bool(row2["request_voice_steer"]),
        voice_steer_note=row2["voice_steer_note"],
        signed_digest=row2_signed_digest,
        eip3009_signature=None,
        policy_epoch=row2["policy_epoch"],
        cumulative_spent_micro_usdc=row2["cumulative_spent_micro_usdc"],
        device_ts_ms=row2["device_ts_ms"],
    )
    receipt2_digest = compute_canonical_receipt_digest(receipt2)
    verify_compact_low_s_signature(receipt2_digest, row2_receipt_sig, row2_pubkey)

    print("\n  --- Row 2 (LIVE Rust T3 DENY /api/trap: $45.00 USDC + Speak-to-Steer) ---")
    print(f"    challenge_id         : {receipt2.challenge_id}")
    print(f"    to / value           : 0x{intent2.to_addr.hex()} / {intent2.value_micro_usdc} ($45.000000)")
    print(f"    voice_steer_note     : {receipt2.voice_steer_note!r}")
    print(f"    domain_separator     : 0x{ds2.hex()}")
    print(f"    struct_hash          : 0x{sh2.hex()}")
    print(f"    recomputed digest    : 0x{digest2.hex()}")
    print(f"    receipt_v1_digest    : 0x{receipt2_digest.hex()}")
    print("  [PASS] Row 2 EIP-3009 digest == Rust signed_digest")
    print("  [PASS] Row 2 64B SIGNET_RECEIPT_V1 sig (with voice_steer_note, no eip3009_sig) verified")

    return intent1, receipt1, row1_eip3009_sig, row1_receipt_sig, row1_pubkey


def verify_negative_break_it_tests(
    intent: Eip3009Intent,
    receipt: ReceiptFields,
    eip3009_sig65: bytes,
    receipt_sig64: bytes,
    signer_pubkey: bytes,
) -> None:
    print("\n" + "=" * 78)
    print("PART 3: AUTOMATED NEGATIVE ('BREAK IT') ANTI-TAMPERING TESTS ON LIVE RUST SIGS")
    print("=" * 78)

    _, _, orig_eip3009_digest = compute_eip3009_digest(intent)
    orig_receipt_digest = compute_canonical_receipt_digest(receipt)

    # Neg 1: Flip 1 bit (^ 1) in EIP-3009 value_micro_usdc
    tampered_value_intent = dataclasses.replace(
        intent, value_micro_usdc=intent.value_micro_usdc ^ 1
    )
    _, _, d_val = compute_eip3009_digest(tampered_value_intent)
    if d_val == orig_eip3009_digest:
        raise CryptoVerificationError("Neg 1 failed: value_micro_usdc ^ 1 did not alter digest")
    _, rec_pub_val, rec_addr_val = recover_eip3009_signer(d_val, eip3009_sig65)
    if rec_pub_val == signer_pubkey:
        raise CryptoVerificationError("Neg 1 failed: tampered value_micro_usdc recovered same signer")
    try:
        verify_compact_low_s_signature(d_val, eip3009_sig65[:64], signer_pubkey)
    except CryptoVerificationError:
        pass
    else:
        raise CryptoVerificationError("Neg 1 failed: tampered value_micro_usdc passed verify_digest")
    print(
        f"  [PASS] Neg 1 (value_micro_usdc ^ 1: {intent.value_micro_usdc} -> "
        f"{tampered_value_intent.value_micro_usdc}):\n"
        f"         digest changed -> 0x{d_val.hex()}\n"
        f"         recovered wrong signer {rec_addr_val} != real signer & verify_digest failed (REJECTED)"
    )

    # Neg 2: Flip 1 bit (^ 1) in EIP-3009 `to` address
    tampered_to = bytearray(intent.to_addr)
    tampered_to[-1] ^= 1
    tampered_to_intent = dataclasses.replace(intent, to_addr=bytes(tampered_to))
    _, _, d_to = compute_eip3009_digest(tampered_to_intent)
    if d_to == orig_eip3009_digest:
        raise CryptoVerificationError("Neg 2 failed: to ^ 1 did not alter digest")
    _, rec_pub_to, rec_addr_to = recover_eip3009_signer(d_to, eip3009_sig65)
    if rec_pub_to == signer_pubkey:
        raise CryptoVerificationError("Neg 2 failed: tampered `to` recovered same signer")
    try:
        verify_compact_low_s_signature(d_to, eip3009_sig65[:64], signer_pubkey)
    except CryptoVerificationError:
        pass
    else:
        raise CryptoVerificationError("Neg 2 failed: tampered `to` passed verify_digest")
    print(
        f"  [PASS] Neg 2 (to[-1] ^ 1: 0x{intent.to_addr.hex()} -> 0x{tampered_to.hex()}):\n"
        f"         digest changed -> 0x{d_to.hex()}\n"
        f"         recovered wrong signer {rec_addr_to} != real signer & verify_digest failed (REJECTED)"
    )

    # Neg 3: Flip 1 bit (^ 1) in EIP-3009 `nonce`
    tampered_nonce = bytearray(intent.nonce)
    tampered_nonce[-1] ^= 1
    tampered_nonce_intent = dataclasses.replace(intent, nonce=bytes(tampered_nonce))
    _, _, d_nonce = compute_eip3009_digest(tampered_nonce_intent)
    if d_nonce == orig_eip3009_digest:
        raise CryptoVerificationError("Neg 3 failed: nonce ^ 1 did not alter digest")
    _, rec_pub_nonce, rec_addr_nonce = recover_eip3009_signer(d_nonce, eip3009_sig65)
    if rec_pub_nonce == signer_pubkey:
        raise CryptoVerificationError("Neg 3 failed: tampered `nonce` recovered same signer")
    try:
        verify_compact_low_s_signature(d_nonce, eip3009_sig65[:64], signer_pubkey)
    except CryptoVerificationError:
        pass
    else:
        raise CryptoVerificationError("Neg 3 failed: tampered `nonce` passed verify_digest")
    print(
        f"  [PASS] Neg 3 (nonce[-1] ^ 1):\n"
        f"         digest changed -> 0x{d_nonce.hex()}\n"
        f"         recovered wrong signer {rec_addr_nonce} != real signer & verify_digest failed (REJECTED)"
    )

    # Neg 4: Mutate receipt decision (ALLOW -> DENY)
    tampered_decision_receipt = dataclasses.replace(receipt, decision="DENY")
    d_dec = compute_canonical_receipt_digest(tampered_decision_receipt)
    if d_dec == orig_receipt_digest:
        raise CryptoVerificationError("Neg 4 failed: decision ALLOW -> DENY did not alter digest")
    try:
        verify_compact_low_s_signature(d_dec, receipt_sig64, signer_pubkey)
    except CryptoVerificationError as exc:
        print(
            f"  [PASS] Neg 4 (receipt decision ALLOW -> DENY):\n"
            f"         digest changed -> 0x{d_dec.hex()}\n"
            f"         64B receipt sig rejected: {exc}"
        )
    else:
        raise CryptoVerificationError("Neg 4 failed: tampered decision unexpectedly verified")

    # Neg 5: Flip 1 bit (^ 1) in bound eip3009_signature inside receipt
    tampered_bound_sig = bytearray(eip3009_sig65)
    tampered_bound_sig[0] ^= 1
    tampered_bound_receipt = dataclasses.replace(
        receipt, eip3009_signature=bytes(tampered_bound_sig)
    )
    d_bound = compute_canonical_receipt_digest(tampered_bound_receipt)
    if d_bound == orig_receipt_digest:
        raise CryptoVerificationError("Neg 5 failed: bound eip3009_sig ^ 1 did not alter digest")
    try:
        verify_compact_low_s_signature(d_bound, receipt_sig64, signer_pubkey)
    except CryptoVerificationError as exc:
        print(
            f"  [PASS] Neg 5 (receipt-bound eip3009_signature[0] ^ 1):\n"
            f"         digest changed -> 0x{d_bound.hex()}\n"
            f"         64B receipt sig rejected: {exc}"
        )
    else:
        raise CryptoVerificationError("Neg 5 failed: tampered bound sig unexpectedly verified")

    # Neg 6: High-S malleability rejection on 65-byte EIP-3009 signature
    s_eip = int.from_bytes(eip3009_sig65[32:64], "big")
    high_s_eip = SECP256K1_N - s_eip
    flipped_v = 28 if eip3009_sig65[64] == 27 else 27
    malleated_eip65 = eip3009_sig65[:32] + high_s_eip.to_bytes(32, "big") + bytes([flipped_v])
    try:
        recover_eip3009_signer(orig_eip3009_digest, malleated_eip65)
    except CryptoVerificationError as exc:
        print(f"  [PASS] Neg 6 (high-S malleated 65B EIP-3009 sig): {exc}")
    else:
        raise CryptoVerificationError("Neg 6 failed: high-S 65B EIP-3009 sig was accepted")

    # Neg 7: High-S malleability rejection on 64-byte compact receipt signature
    s_rec = int.from_bytes(receipt_sig64[32:64], "big")
    high_s_rec = SECP256K1_N - s_rec
    malleated_rec64 = receipt_sig64[:32] + high_s_rec.to_bytes(32, "big")
    try:
        verify_compact_low_s_signature(orig_receipt_digest, malleated_rec64, signer_pubkey)
    except CryptoVerificationError as exc:
        print(f"  [PASS] Neg 7 (high-S malleated 64B receipt sig): {exc}")
    else:
        raise CryptoVerificationError("Neg 7 failed: high-S 64B receipt sig was accepted")

    # Neg 8: Invalid recovery byte v (v not in {27, 28})
    bad_v_sig = eip3009_sig65[:64] + bytes([eip3009_sig65[64] ^ 0x80])
    try:
        recover_eip3009_signer(orig_eip3009_digest, bad_v_sig)
    except CryptoVerificationError as exc:
        print(f"  [PASS] Neg 8 (invalid recovery byte v={bad_v_sig[64]}): {exc}")
    else:
        raise CryptoVerificationError("Neg 8 failed: invalid recovery byte was accepted")

    # Neg 9: Valid-range v parity flip (27 <-> 28) with valid low-S (r, s) must recover wrong pubkey
    wrong_parity_v = 28 if eip3009_sig65[64] == 27 else 27
    wrong_parity_sig = eip3009_sig65[:64] + bytes([wrong_parity_v])
    _, rec_wrong_v_pk, rec_wrong_v_addr = recover_eip3009_signer(
        orig_eip3009_digest, wrong_parity_sig
    )
    if rec_wrong_v_pk == signer_pubkey:
        raise CryptoVerificationError(
            f"Neg 9 failed: flipped parity v={wrong_parity_v} still recovered original signer_pubkey"
        )
    print(
        f"  [PASS] Neg 9 (valid-range v parity flip {eip3009_sig65[64]} -> {wrong_parity_v}): "
        f"recovered wrong signer {rec_wrong_v_addr} (pubkey 0x{rec_wrong_v_pk.hex()[:16]}...) != signer_pubkey"
    )


def git_short_head() -> str:
    proc = subprocess.run(
        ["git", "rev-parse", "--short", "HEAD"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    return proc.stdout.strip() if proc.returncode == 0 else "unknown"


def unique_json_keys(pairs: list[tuple[str, object]]) -> dict:
    result = {}
    for key, value in pairs:
        if key in result:
            raise CryptoVerificationError(f"duplicate JSON field: {key}")
        result[key] = value
    return result


def verify_opencode_receipt(fixture: dict, try_commit: Optional[str] = None) -> None:
    """Verify the public hardware receipt without the board, database or credentials."""
    action, row = fixture["host_action"], fixture["signed_receipt"]
    pin = bytes.fromhex("02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b")
    assert_eq("hardware signer pin", bytes.fromhex(row["signer_pubkey_hex"]), pin)
    assert_eq("receipt decision", row["decision"], "ALLOW")
    assert_eq("receipt effective tier", row["effective_tier"], "T2")
    assert_eq("Git remote", action["remote"], "https://github.com/epicexcelsior/signet-demo.git")
    assert_eq("Git branch", action["branch"], "main")
    if action["force"] is not False:
        raise CryptoVerificationError("expected a non-force Git push")
    commit = action["commit"]
    if not isinstance(commit, str) or not GIT_COMMIT.fullmatch(commit):
        raise CryptoVerificationError("recorded Git commit must be 40 lowercase hex characters")
    for field in ("protocol_version", "policy_epoch", "cumulative_spent_micro_usdc", "device_ts_ms"):
        if type(row[field]) is not int:
            raise CryptoVerificationError(f"receipt {field} must be an integer")
    if type(row["request_voice_steer"]) is not bool:
        raise CryptoVerificationError("receipt request_voice_steer must be a boolean")
    assert_eq("receipt protocol version", row["protocol_version"], 1)
    assert_eq("Git receipt payment signature", row["eip3009_signature_hex"], None)

    def action_digest(commit: str) -> bytes:
        canonical = json.dumps(
            ["SIGNET_GIT_PUSH_V1", action["remote"], action["branch"], action["force"], commit],
            separators=(",", ":"),
        )
        return keccak256(canonical.encode("utf-8"))

    signed_digest = bytes.fromhex(row["signed_digest_hex"])
    assert_eq("canonical Git action digest", action_digest(commit), signed_digest)
    receipt = ReceiptFields(
        v=row["protocol_version"],
        challenge_id=row["challenge_id"],
        effective_tier=row["effective_tier"],
        decision=row["decision"],
        request_voice_steer=row["request_voice_steer"],
        voice_steer_note=row["voice_steer_note"],
        signed_digest=signed_digest,
        eip3009_signature=None,
        policy_epoch=row["policy_epoch"],
        cumulative_spent_micro_usdc=row["cumulative_spent_micro_usdc"],
        device_ts_ms=row["device_ts_ms"],
    )
    signature = bytes.fromhex(row["signature_hex"])
    verify_compact_low_s_signature(compute_canonical_receipt_digest(receipt), signature, pin)

    changed_commit = ("0" if commit[0] != "0" else "1") + commit[1:]
    candidate = changed_commit if try_commit is None else try_commit
    candidate_receipt = dataclasses.replace(receipt, signed_digest=action_digest(candidate))
    try:
        verify_compact_low_s_signature(
            compute_canonical_receipt_digest(candidate_receipt), signature, pin
        )
    except ReceiptSignatureMismatch as exc:
        if try_commit is not None:
            raise CryptoVerificationError(f"Git commit {candidate} rejected by receipt signature") from exc
    else:
        if try_commit is None:
            raise CryptoVerificationError("changed Git commit unexpectedly verified")

    print("\n  Recorded Git approval")
    print(f"  [PASS] T2 ALLOW for {commit} to {action['remote']} on {action['branch']} (force=false)")
    print(f"  [PASS] Receipt signature matches pinned signer {pin.hex()}")
    if try_commit is None:
        print(f"  [PASS] Changed commit {candidate} rejected by receipt signature")
    else:
        print(f"  [PASS] Supplied commit {candidate} verified by receipt signature")
    print("  The signed action digest binds the remote, branch, force flag, and commit.")
    print("  Kev advice, sandbox isolation, physical review, and GitHub delivery require separate evidence.")


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify Signet signatures independently of the Rust implementation.",
        allow_abbrev=False,
    )
    parser.add_argument("--opencode-receipt", action="store_true", help="verify only the recorded Git approval")
    parser.add_argument("--try-commit", metavar="SHA", help="verify a candidate commit against the receipt signature")
    args = parser.parse_args()
    if args.try_commit is not None:
        if not args.opencode_receipt:
            parser.error("--try-commit requires --opencode-receipt")
        if not GIT_COMMIT.fullmatch(args.try_commit):
            parser.error("--try-commit requires a commit SHA of 40 lowercase hex characters")

    if not args.opencode_receipt:
        now_utc = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        print("=" * 78)
        print("SIGNET INDEPENDENT CRYPTOGRAPHIC VERIFIER")
        print("=" * 78)
        print(f"  Timestamp (UTC) : {now_utc}")
        print(f"  Git HEAD        : {git_short_head()}")
        print(f"  Python          : {platform.python_version()}")
        print(f"  Cryptodome      : {Cryptodome.__version__}")
        print(f"  ecdsa           : {ecdsa.__version__}")

    try:
        fixture = json.loads(
            OPENCODE_RECEIPT.read_text(encoding="utf-8"), object_pairs_hook=unique_json_keys
        )
        verify_opencode_receipt(fixture, args.try_commit)
        if not args.opencode_receipt:
            verify_golden_vectors()
            intent1, receipt1, eip_sig, rec_sig, pubkey = verify_live_signet_proxy()
            verify_negative_break_it_tests(intent1, receipt1, eip_sig, rec_sig, pubkey)
    except Exception as exc:
        print(f"\nVERIFICATION FAILED: {exc}", file=sys.stderr)
        return 1

    print("\n" + "=" * 78)
    print("INDEPENDENT CRYPTOGRAPHIC VERIFICATION PASSED")
    print("=" * 78)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
