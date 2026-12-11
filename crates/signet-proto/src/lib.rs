#![no_std]

extern crate alloc;

pub mod bit_sprites;
pub mod eip3009;
pub mod friction;
pub mod oled_scene;
pub mod policy;
pub mod types;

pub use eip3009::{
    domain_separator, keccak256, signing_digest, struct_hash, EIP712_DOMAIN_TYPEHASH,
    TRANSFER_WITH_AUTHORIZATION_TYPEHASH,
};
pub use friction::{FrictionInput, FrictionSession, FrictionStatus, HEX_ALPHABET};
pub use policy::{
    AllowedRecipient, EscalationReason, PolicyConfig, PolicyRejection, PolicyState, PolicyVerdict,
    DEFAULT_MAX_CUMULATIVE_MICRO_USDC, DEFAULT_MAX_PER_CALL_MICRO_USDC, OWC_QUANTUM_MICRO_USDC,
};
pub use types::{
    canonical_receipt_digest, ActionKind, ChallengeRequest, Decision, Eip3009Intent, HeartbeatPing,
    HeartbeatPong, RiskTier, SignedReceipt, UiTick, WireFrame,
};

/// Wire protocol version for IntentEnvelope v1.
pub const PROTOCOL_VERSION: u8 = 1;

/// Fail-closed heartbeat timeout in milliseconds.
pub const HEARTBEAT_TIMEOUT_MS: u64 = 3_000;

/// Maximum relative challenge lifetime in milliseconds.
pub const MAX_CHALLENGE_TTL_MS: u64 = 300_000;

/// Maximum NDJSON wire frame length in bytes.
pub const MAX_FRAME_BYTES: usize = 4_096;
