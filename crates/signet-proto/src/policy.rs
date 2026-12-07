use alloc::{string::String, vec::Vec};

use crate::types::{ActionKind, ChallengeRequest, Eip3009Intent, RiskTier};
use crate::{MAX_CHALLENGE_TTL_MS, PROTOCOL_VERSION};

/// Default per-call autonomous x402 cap: $0.10 USDC (6 decimals).
pub const DEFAULT_MAX_PER_CALL_MICRO_USDC: u64 = 100_000;

/// Default monotonic cumulative x402 cap: $1.00 USDC (6 decimals).
pub const DEFAULT_MAX_CUMULATIVE_MICRO_USDC: u64 = 1_000_000;

/// Hardware One-Way Counter spend quantum: $0.01 USDC (10_000 micro-USDC per OWC tick).
pub const OWC_QUANTUM_MICRO_USDC: u64 = 10_000;

/// Maximum bounded replay-cache entries kept in memory on-device.
const MAX_REPLAY_NONCES: usize = 256;

/// A recipient eligible for autonomous payments within one EIP-712 domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedRecipient {
    pub chain_id: u64,
    pub verifying_contract: [u8; 20],
    pub recipient: [u8; 20],
    pub token_name: String,
    pub token_version: String,
}

impl AllowedRecipient {
    pub fn base_usdc(recipient: [u8; 20]) -> Self {
        Self {
            chain_id: 8453,
            verifying_contract: [
                0x83, 0x35, 0x89, 0xfc, 0xd6, 0xed, 0xb6, 0xe0, 0x8f, 0x4c, 0x7c, 0x32, 0xd4, 0xf7,
                0x1b, 0x54, 0xbd, 0xa0, 0x29, 0x13,
            ],
            recipient,
            token_name: "USD Coin".into(),
            token_version: "2".into(),
        }
    }

    fn matches(&self, intent: &Eip3009Intent) -> bool {
        self.chain_id == intent.chain_id
            && self.verifying_contract == intent.verifying_contract
            && self.recipient == intent.to
            && self.token_name == intent.token_name
            && self.token_version == intent.token_version
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyConfig {
    pub max_per_call_micro_usdc: u64,
    pub max_cumulative_micro_usdc: u64,
    pub allowlist: Vec<AllowedRecipient>,
    pub policy_epoch: u32,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            max_per_call_micro_usdc: DEFAULT_MAX_PER_CALL_MICRO_USDC,
            max_cumulative_micro_usdc: DEFAULT_MAX_CUMULATIVE_MICRO_USDC,
            allowlist: Vec::new(),
            policy_epoch: 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscalationReason {
    None,
    UnknownRecipient,
    PerCallCapExceeded,
    CumulativeQuotaExceeded,
    EmptySummaryEscalation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyRejection {
    ProtocolVersionMismatch { got: u8, expected: u8 },
    KillSwitchDisarmed,
    ReplayNonce,
    ExpiredChallenge,
    InvalidTtl,
    MissingEip3009Intent,
    NonceMismatch,
    ArithmeticOverflow,
    OwcOverflow,
    StaleCommitPlan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyVerdict {
    pub effective_tier: RiskTier,
    pub reason: EscalationReason,
    pub projected_cumulative_micro_usdc: u64,
}

#[derive(Debug, Clone)]
pub struct PolicyState {
    config: PolicyConfig,
    armed: bool,
    cumulative_spent_micro_usdc: u64,
    seen_nonces: Vec<[u8; 32]>,
}

impl PolicyState {
    pub fn new(config: PolicyConfig, initial_spent_micro_usdc: u64) -> Self {
        Self {
            config,
            armed: true,
            cumulative_spent_micro_usdc: initial_spent_micro_usdc,
            seen_nonces: Vec::new(),
        }
    }

    /// Reconstruct policy state from a hardware One-Way Counter value.
    pub fn from_owc_ticks(config: PolicyConfig, owc_ticks: u32) -> Self {
        let spent = (owc_ticks as u64).saturating_mul(OWC_QUANTUM_MICRO_USDC);
        Self::new(config, spent)
    }

    pub fn set_armed(&mut self, armed: bool) {
        self.armed = armed;
    }

    pub fn is_armed(&self) -> bool {
        self.armed
    }

    pub fn cumulative_spent_micro_usdc(&self) -> u64 {
        self.cumulative_spent_micro_usdc
    }

    pub fn policy_epoch(&self) -> u32 {
        self.config.policy_epoch
    }

    pub fn config(&self) -> &PolicyConfig {
        &self.config
    }

    /// Returns how many OWC ticks (ceiling of `$0.01` quanta) are required to
    /// advance hardware monotonic state from `old_spent` to `new_spent`.
    pub fn owc_ticks_delta(old_spent: u64, new_spent: u64) -> Result<u32, PolicyRejection> {
        let old_ticks = old_spent.div_ceil(OWC_QUANTUM_MICRO_USDC);
        let new_ticks = new_spent.div_ceil(OWC_QUANTUM_MICRO_USDC);
        u32::try_from(new_ticks.saturating_sub(old_ticks)).map_err(|_| PolicyRejection::OwcOverflow)
    }

    /// Evaluates a host challenge without mutating spend counters or replay cache.
    ///
    /// Guarantees:
    /// - Rejects immediately if `armed == false` (`KillSwitchDisarmed`).
    /// - Rejects replayed nonces and expired requests.
    /// - Computes `effective_tier = max(host_claimed_tier, policy_tier)` so an
    ///   untrusted host can NEVER downgrade a high-risk payment or tool call.
    pub fn evaluate(
        &self,
        req: &ChallengeRequest,
        now_ms: u64,
    ) -> Result<PolicyVerdict, PolicyRejection> {
        self.evaluate_at_expiry(req, now_ms > req.expires_ms)
    }

    /// Evaluates a challenge using monotonic milliseconds since local receipt.
    pub fn evaluate_with_elapsed(
        &self,
        req: &ChallengeRequest,
        elapsed_ms: u64,
    ) -> Result<PolicyVerdict, PolicyRejection> {
        self.evaluate_at_expiry(req, elapsed_ms > req.ttl_ms)
    }

    fn evaluate_at_expiry(
        &self,
        req: &ChallengeRequest,
        expired: bool,
    ) -> Result<PolicyVerdict, PolicyRejection> {
        if req.v != PROTOCOL_VERSION {
            return Err(PolicyRejection::ProtocolVersionMismatch {
                got: req.v,
                expected: PROTOCOL_VERSION,
            });
        }
        if !self.armed {
            return Err(PolicyRejection::KillSwitchDisarmed);
        }
        if req.ttl_ms > MAX_CHALLENGE_TTL_MS {
            return Err(PolicyRejection::InvalidTtl);
        }
        if expired {
            return Err(PolicyRejection::ExpiredChallenge);
        }
        if self.seen_nonces.contains(&req.nonce) {
            return Err(PolicyRejection::ReplayNonce);
        }

        match req.kind {
            ActionKind::ToolCall => {
                let (min_tier, reason) = if req.summary_lines.is_empty() {
                    (RiskTier::T1, EscalationReason::EmptySummaryEscalation)
                } else {
                    (RiskTier::T0, EscalationReason::None)
                };
                let effective_tier = if req.host_claimed_tier > min_tier {
                    req.host_claimed_tier
                } else {
                    min_tier
                };
                Ok(PolicyVerdict {
                    effective_tier,
                    reason,
                    projected_cumulative_micro_usdc: self.cumulative_spent_micro_usdc,
                })
            }
            ActionKind::X402Payment => {
                let intent = req
                    .eip3009
                    .as_ref()
                    .ok_or(PolicyRejection::MissingEip3009Intent)?;
                if intent.nonce != req.nonce {
                    return Err(PolicyRejection::NonceMismatch);
                }
                let projected = self
                    .cumulative_spent_micro_usdc
                    .checked_add(intent.value_micro_usdc)
                    .ok_or(PolicyRejection::ArithmeticOverflow)?;

                let is_allowlisted = self
                    .config
                    .allowlist
                    .iter()
                    .any(|entry| entry.matches(intent));
                let (policy_tier, reason) = if !is_allowlisted {
                    (RiskTier::T3, EscalationReason::UnknownRecipient)
                } else if projected > self.config.max_cumulative_micro_usdc {
                    (RiskTier::T3, EscalationReason::CumulativeQuotaExceeded)
                } else if intent.value_micro_usdc > self.config.max_per_call_micro_usdc {
                    (RiskTier::T2, EscalationReason::PerCallCapExceeded)
                } else {
                    (RiskTier::T0, EscalationReason::None)
                };

                let effective_tier = if req.host_claimed_tier > policy_tier {
                    req.host_claimed_tier
                } else {
                    policy_tier
                };

                Ok(PolicyVerdict {
                    effective_tier,
                    reason,
                    projected_cumulative_micro_usdc: projected,
                })
            }
        }
    }

    /// Plans an approved challenge against its wall-clock expiry without changing state.
    pub fn plan_commit(
        &self,
        req: &ChallengeRequest,
        now_ms: u64,
    ) -> Result<(PolicyVerdict, u32), PolicyRejection> {
        self.plan_commit_at_expiry(req, now_ms > req.expires_ms)
    }

    /// Plans an approved challenge using monotonic milliseconds since local receipt.
    pub fn plan_commit_with_elapsed(
        &self,
        req: &ChallengeRequest,
        elapsed_ms: u64,
    ) -> Result<(PolicyVerdict, u32), PolicyRejection> {
        self.plan_commit_at_expiry(req, elapsed_ms > req.ttl_ms)
    }

    fn plan_commit_at_expiry(
        &self,
        req: &ChallengeRequest,
        expired: bool,
    ) -> Result<(PolicyVerdict, u32), PolicyRejection> {
        let verdict = self.evaluate_at_expiry(req, expired)?;
        let owc_delta = Self::owc_ticks_delta(
            self.cumulative_spent_micro_usdc,
            verdict.projected_cumulative_micro_usdc,
        )?;
        Ok((verdict, owc_delta))
    }

    /// Records the nonce and spend for a planned approval after all hardware ticks succeed.
    ///
    /// Serialize planning, hardware increments, and application for the same unchanged request.
    /// If increments partially succeed, recover from the hardware value before planning again.
    pub fn apply_committed_approval(
        &mut self,
        req: &ChallengeRequest,
        verdict: PolicyVerdict,
    ) -> Result<(), PolicyRejection> {
        let (current_verdict, _) = self.plan_commit_at_expiry(req, false)?;
        if current_verdict != verdict {
            return Err(PolicyRejection::StaleCommitPlan);
        }
        self.record_approval(req, verdict);
        Ok(())
    }

    /// Commits an approval in memory for callers without hardware counters.
    pub fn commit_approval(
        &mut self,
        req: &ChallengeRequest,
        now_ms: u64,
    ) -> Result<(PolicyVerdict, u32), PolicyRejection> {
        let (verdict, owc_delta) = self.plan_commit(req, now_ms)?;
        self.record_approval(req, verdict);
        Ok((verdict, owc_delta))
    }

    fn record_approval(&mut self, req: &ChallengeRequest, verdict: PolicyVerdict) {
        self.cumulative_spent_micro_usdc = verdict.projected_cumulative_micro_usdc;

        if self.seen_nonces.len() >= MAX_REPLAY_NONCES {
            self.seen_nonces.remove(0);
        }
        self.seen_nonces.push(req.nonce);
    }
}
