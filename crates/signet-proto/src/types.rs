use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha3::{Digest, Keccak256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RiskTier {
    T0 = 0,
    T1 = 1,
    T2 = 2,
    T3 = 3,
}

impl RiskTier {
    pub const fn as_str(self) -> &'static str {
        match self {
            RiskTier::T0 => "T0",
            RiskTier::T1 => "T1",
            RiskTier::T2 => "T2",
            RiskTier::T3 => "T3",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    ToolCall,
    X402Payment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Decision {
    Allow,
    Deny,
    KillSwitch,
    Timeout,
}

impl Decision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Decision::Allow => "ALLOW",
            Decision::Deny => "DENY",
            Decision::KillSwitch => "KILL_SWITCH",
            Decision::Timeout => "TIMEOUT",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eip3009Intent {
    pub chain_id: u64,
    pub token_name: String,
    pub token_version: String,
    #[serde(with = "hex_array_20")]
    pub verifying_contract: [u8; 20],
    #[serde(with = "hex_array_20")]
    pub from: [u8; 20],
    #[serde(with = "hex_array_20")]
    pub to: [u8; 20],
    pub value_micro_usdc: u64,
    pub valid_after: u64,
    pub valid_before: u64,
    #[serde(with = "hex_array_32")]
    pub nonce: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChallengeRequest {
    pub v: u8,
    pub challenge_id: String,
    #[serde(with = "hex_array_32")]
    pub nonce: [u8; 32],
    pub ts_ms: u64,
    pub expires_ms: u64,
    /// Lifetime measured from local receipt. Defaults to zero for legacy wall-clock callers.
    #[serde(default)]
    pub ttl_ms: u64,
    pub kind: ActionKind,
    /// Advisory tier claimed by the untrusted host. Vault will only escalate, never downgrade.
    pub host_claimed_tier: RiskTier,
    pub summary_lines: Vec<String>,
    #[serde(with = "hex_array_32")]
    pub action_hash: [u8; 32],
    /// 2-character uppercase hex confirmation code (e.g. "A7") used for T3 friction.
    pub confirm_code: Option<String>,
    pub eip3009: Option<Eip3009Intent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedReceipt {
    pub v: u8,
    pub challenge_id: String,
    pub effective_tier: RiskTier,
    pub decision: Decision,
    pub request_voice_steer: bool,
    pub voice_steer_note: Option<String>,
    #[serde(with = "hex_array_32")]
    pub signed_digest: [u8; 32],
    #[serde(with = "hex_vec")]
    pub signature: Vec<u8>,
    /// EVM TransferWithAuthorization signature (`r || s || v`) for x402 approvals.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "opt_hex_vec")]
    pub eip3009_signature: Option<Vec<u8>>,
    #[serde(with = "hex_vec")]
    pub signer_pubkey: Vec<u8>,
    pub policy_epoch: u32,
    pub cumulative_spent_micro_usdc: u64,
    pub device_ts_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeartbeatPing {
    pub v: u8,
    pub ts_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeartbeatPong {
    pub v: u8,
    pub armed: bool,
    pub cumulative_spent_micro_usdc: u64,
    pub device_ts_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "frame", rename_all = "snake_case")]
pub enum WireFrame {
    Ping(HeartbeatPing),
    Pong(HeartbeatPong),
    Challenge(ChallengeRequest),
    Receipt(SignedReceipt),
    UiTick(UiTick),
}

/// Best-effort UI observation; never authorizes an action or replaces a receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiTick {
    pub v: u8,
    pub state: String,
    pub scroll_idx: u16,
    pub scroll_total: u16,
    pub armed: bool,
    pub anim_frame: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dial_delta: Option<i8>,
    /// Net detents since boot, so dropping an observation cannot move the mirror out of sync.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dial_position: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel_char: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialed_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent_micro_usdc: Option<u64>,
    /// Exact 128x64 OLED framebuffer: 1,024 bytes in SSD1309 page order,
    /// encoded as 2,048 lowercase hex characters without a prefix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oled_frame: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok_pressed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deny_pressed: Option<bool>,
}

/// Deterministic domain-separated digest of receipt fields signed by `signet-vault`.
///
/// For `X402Payment` ALLOW receipts, `signed_digest` is the on-device EIP-3009
/// signing digest and `eip3009_signature` is the signature over it. For
/// `ToolCall` receipts, `signed_digest` is `request.action_hash`.
/// Each optional field is encoded as tag 0 when absent or tag 1 followed by
/// its big-endian `u32` byte length and its bytes when present.
#[allow(clippy::too_many_arguments)]
pub fn canonical_receipt_digest(
    v: u8,
    challenge_id: &str,
    effective_tier: RiskTier,
    decision: Decision,
    request_voice_steer: bool,
    voice_steer_note: Option<&str>,
    signed_digest: &[u8; 32],
    eip3009_signature: Option<&[u8]>,
    policy_epoch: u32,
    cumulative_spent_micro_usdc: u64,
    device_ts_ms: u64,
) -> [u8; 32] {
    let mut hasher = Keccak256::new();
    hasher.update(b"SIGNET_RECEIPT_V1");
    hasher.update([v]);
    hasher.update((challenge_id.len() as u32).to_be_bytes());
    hasher.update(challenge_id.as_bytes());
    hasher.update([effective_tier as u8]);
    hasher.update([match decision {
        Decision::Allow => 1,
        Decision::Deny => 2,
        Decision::KillSwitch => 3,
        Decision::Timeout => 4,
    }]);
    hasher.update([u8::from(request_voice_steer)]);
    hash_optional_bytes(&mut hasher, voice_steer_note.map(str::as_bytes));
    hasher.update(signed_digest);
    hash_optional_bytes(&mut hasher, eip3009_signature);
    hasher.update(policy_epoch.to_be_bytes());
    hasher.update(cumulative_spent_micro_usdc.to_be_bytes());
    hasher.update(device_ts_ms.to_be_bytes());
    let out = hasher.finalize();
    let mut digest = [0u8; 32];
    digest.copy_from_slice(&out);
    digest
}

fn hash_optional_bytes(hasher: &mut Keccak256, value: Option<&[u8]>) {
    match value {
        None => hasher.update([0]),
        Some(bytes) => {
            hasher.update([1]);
            hasher.update((bytes.len() as u32).to_be_bytes());
            hasher.update(bytes);
        }
    }
}

pub mod hex_array_20 {
    use super::*;
    use serde::de::Error;

    pub fn serialize<S: Serializer>(bytes: &[u8; 20], s: S) -> Result<S::Ok, S::Error> {
        let mut out = String::with_capacity(42);
        out.push_str("0x");
        out.push_str(&hex::encode(bytes));
        s.serialize_str(&out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 20], D::Error> {
        let raw = String::deserialize(d)?;
        let stripped = raw
            .strip_prefix("0x")
            .or_else(|| raw.strip_prefix("0X"))
            .unwrap_or(&raw);
        let decoded = hex::decode(stripped).map_err(D::Error::custom)?;
        let arr: [u8; 20] = decoded
            .try_into()
            .map_err(|_| D::Error::custom("expected 20-byte hex address"))?;
        Ok(arr)
    }
}

pub mod hex_array_32 {
    use super::*;
    use serde::de::Error;

    pub fn serialize<S: Serializer>(bytes: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        let mut out = String::with_capacity(66);
        out.push_str("0x");
        out.push_str(&hex::encode(bytes));
        s.serialize_str(&out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        let raw = String::deserialize(d)?;
        let stripped = raw
            .strip_prefix("0x")
            .or_else(|| raw.strip_prefix("0X"))
            .unwrap_or(&raw);
        let decoded = hex::decode(stripped).map_err(D::Error::custom)?;
        let arr: [u8; 32] = decoded
            .try_into()
            .map_err(|_| D::Error::custom("expected 32-byte hex value"))?;
        Ok(arr)
    }
}

pub mod hex_vec {
    use super::*;
    use serde::de::Error;

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        decode(&String::deserialize(d)?)
    }

    pub(super) fn encode(bytes: &[u8]) -> String {
        let mut out = String::with_capacity(2 + bytes.len() * 2);
        out.push_str("0x");
        out.push_str(&hex::encode(bytes));
        out
    }

    pub(super) fn decode<E: Error>(raw: &str) -> Result<Vec<u8>, E> {
        let stripped = raw
            .strip_prefix("0x")
            .or_else(|| raw.strip_prefix("0X"))
            .unwrap_or(raw);
        hex::decode(stripped).map_err(E::custom)
    }
}

mod opt_hex_vec {
    use super::*;
    use serde::{de::Error as _, ser::Error as _};

    const EIP3009_SIGNATURE_BYTES: usize = 65;

    pub fn serialize<S: Serializer>(bytes: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match bytes {
            Some(bytes) if bytes.len() == EIP3009_SIGNATURE_BYTES => {
                s.serialize_some(&hex_vec::encode(bytes))
            }
            Some(_) => Err(S::Error::custom("expected 65-byte EIP-3009 signature")),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        let Some(raw) = Option::<String>::deserialize(d)? else {
            return Ok(None);
        };
        let bytes = hex_vec::decode::<D::Error>(&raw)?;
        if bytes.len() != EIP3009_SIGNATURE_BYTES {
            return Err(D::Error::custom("expected 65-byte EIP-3009 signature"));
        }
        Ok(Some(bytes))
    }
}
