//! MMU-isolated policy and signing process on CrossBar Dabao.
//!
//! The key uses an application RRAM slot and positive payment quota is backed
//! by Xous keystore's hardware one-way counter. GPIO assignments are tracked
//! in docs/HARDWARE_PINOUT.md.

use k256::ecdsa::signature::hazmat::PrehashSigner;
use k256::ecdsa::{Signature, SigningKey};
use num_traits::FromPrimitive;
use signet_ipc::{VaultIpcExchange, VaultOpcode, SERVER_NAME_SIGNET_VAULT};
use signet_proto::{
    canonical_receipt_digest, signing_digest, ActionKind, AllowedRecipient, ChallengeRequest,
    Decision, FrictionSession, FrictionStatus, HeartbeatPong, PolicyConfig, PolicyRejection,
    PolicyState, RiskTier, SignedReceipt, WireFrame, PROTOCOL_VERSION,
};
use xous_ipc::Buffer;

mod hardware;
use hardware::{review_pages, Hardware};

/// Relative index in keystore's APPLICATION range, beyond the Dabao BIO slots.
#[cfg(feature = "board-dabao")]
const SIGNET_KEY_SLOT_INDEX: usize = 140;
#[cfg(feature = "board-dabao")]
const SIGNET_SPEND_OWC_OFFSET: usize = bao1x_api::APP_OWC_BEGIN + 1;
#[cfg(feature = "board-dabao")]
const _: () = assert!(SIGNET_SPEND_OWC_OFFSET == 129);
/// Hardware RRAM wear-out ceiling per OWC slot (`bao1x_hal::acram::ONEWAY_MAX_VALUE`).
const MAX_OWC_TICKS: u32 = 10_000;

#[cfg(feature = "board-dabao")]
const _: () = assert!(SIGNET_SPEND_OWC_OFFSET >= bao1x_api::APP_OWC_BEGIN);
#[cfg(feature = "hw-controls")]
const _: () = assert!(MAX_OWC_TICKS == bao1x_hal::acram::ONEWAY_MAX_VALUE);
#[cfg(all(feature = "board-dabao", feature = "hw-controls"))]
const _: () = assert!(SIGNET_SPEND_OWC_OFFSET < bao1x_hal::acram::MAX_ONEWAY_COUNTERS);

const DEFAULT_ALLOWLISTED_RECIPIENT: [u8; 20] = [0x11; 20];

#[cfg(feature = "board-dabao")]
fn load_or_provision_signing_key(
    ks: &keystore::Keystore,
    xns: &xous_names::XousNames,
) -> SigningKey {
    let raw = ks
        .read_app_key(SIGNET_KEY_SLOT_INDEX)
        .expect("signet-vault: failed to read signing key slot");
    if raw != [0; 32] && raw != [0xff; 32] {
        return SigningKey::from_slice(&raw).expect("signet-vault: invalid stored signing key");
    }

    let trng = bao1x_hal_service::trng::Trng::new(xns).expect("signet-vault: TRNG init failed");
    let mut seed = [0u8; 32];
    for chunk in seed.chunks_exact_mut(4) {
        chunk.copy_from_slice(
            &trng
                .get_u32()
                .expect("signet-vault: TRNG read failed")
                .to_le_bytes(),
        );
    }
    let key = SigningKey::from_slice(&seed).expect("signet-vault: invalid generated signing key");
    ks.write_app_key(SIGNET_KEY_SLOT_INDEX, &seed)
        .expect("signet-vault: failed to persist signing key");
    key
}

#[cfg(all(not(feature = "board-dabao"), not(target_os = "xous")))]
fn ephemeral_signing_key() -> SigningKey {
    SigningKey::random(&mut rand_core::OsRng)
}

#[cfg(all(not(feature = "board-dabao"), target_os = "xous"))]
compile_error!("signet-vault requires board-dabao when built for Xous");

struct SpendCounter {
    #[cfg(feature = "board-dabao")]
    keystore: keystore::Keystore,
    #[cfg(not(feature = "board-dabao"))]
    ticks: u32,
}

impl SpendCounter {
    fn read_policy(&self, config: PolicyConfig) -> (PolicyState, bool) {
        #[cfg(not(feature = "board-dabao"))]
        {
            (PolicyState::from_owc_ticks(config, self.ticks), false)
        }
        #[cfg(feature = "board-dabao")]
        match self.keystore.get_owc(SIGNET_SPEND_OWC_OFFSET) {
            Ok(ticks) => (PolicyState::from_owc_ticks(config, ticks), false),
            Err(err) => {
                log::error!("signet-vault: spend OWC read failed: {:?}", err);
                let cap = config.max_cumulative_micro_usdc;
                (PolicyState::new(config, cap), true)
            }
        }
    }

    fn increment(&mut self, ticks: u32) -> bool {
        if ticks == 0 {
            return true;
        }
        #[cfg(not(feature = "board-dabao"))]
        {
            match self.ticks.checked_add(ticks) {
                Some(updated) if updated <= MAX_OWC_TICKS => {
                    self.ticks = updated;
                }
                _ => return false,
            }
        }
        #[cfg(feature = "board-dabao")]
        {
            let current = match self.keystore.get_owc(SIGNET_SPEND_OWC_OFFSET) {
                Ok(val) => val,
                Err(err) => {
                    log::error!("signet-vault: spend OWC pre-read failed: {:?}", err);
                    return false;
                }
            };
            match current.checked_add(ticks) {
                Some(next) if next <= MAX_OWC_TICKS => {}
                _ => {
                    log::error!(
                        "signet-vault: spend OWC increment ({} + {}) exceeds wear limit {}",
                        current,
                        ticks,
                        MAX_OWC_TICKS
                    );
                    return false;
                }
            }
            for _ in 0..ticks {
                // SAFETY: This is an application offset, outside the system OWC range.
                if let Err(err) = unsafe { self.keystore.inc_owc(SIGNET_SPEND_OWC_OFFSET) } {
                    log::error!("signet-vault: spend OWC increment failed: {:?}", err);
                    return false;
                }
            }
        }
        true
    }
}

struct Vault {
    signing_key: SigningKey,
    counter: SpendCounter,
    policy: PolicyState,
    counter_faulted: bool,
    hardware: Hardware,
}

impl Vault {
    fn resync_after_commit_failure(&mut self) {
        (self.policy, _) = self.counter.read_policy(self.policy.config().clone());
        // Rehydrating from ticks loses the in-memory replay cache. Require a
        // vault restart before any subsequent approvals after a commit fault.
        self.counter_faulted = true;
    }

    fn decide(
        &mut self,
        req: &ChallengeRequest,
        tt: &ticktimer::Ticktimer,
        recv_ms: u64,
        deadline_ms: u64,
    ) -> (RiskTier, Decision, bool) {
        self.policy
            .set_armed(self.hardware.read_hardware_stop_switch_armed());
        if !self.policy.is_armed() {
            return (req.host_claimed_tier, Decision::KillSwitch, false);
        }
        if recv_ms > deadline_ms {
            return (req.host_claimed_tier, Decision::Timeout, false);
        }
        let initial_verdict = match self.policy.evaluate_with_elapsed(req, 0) {
            Ok(verdict) => verdict,
            Err(err) => return (RiskTier::T3, rejection_decision(err), false),
        };
        let tier = initial_verdict.effective_tier;
        if self.counter_faulted {
            return (tier, Decision::Deny, false);
        }

        let pages = if tier == RiskTier::T0 {
            Vec::new()
        } else {
            review_pages(req)
        };
        let mut session = FrictionSession::new(
            tier,
            self.policy.is_armed(),
            pages.len(),
            req.confirm_code.as_deref(),
            &req.nonce,
        );
        let challenge_deadline_ms = recv_ms.saturating_add(req.ttl_ms);
        let is_interactive = !session.is_terminal();
        if is_interactive {
            self.hardware.run_physical_friction_prompt(
                &mut session,
                &pages,
                tt,
                challenge_deadline_ms,
            );
        }
        self.policy
            .set_armed(self.hardware.read_hardware_stop_switch_armed());
        if !self.policy.is_armed() {
            return (tier, Decision::KillSwitch, false);
        }
        // Entry already enforced the 3s host heartbeat; interactive human review
        // runs up to req.ttl_ms, while autonomous T0 remains bounded by heartbeat.
        let effective_deadline_ms = if is_interactive {
            challenge_deadline_ms
        } else {
            deadline_ms.min(challenge_deadline_ms)
        };
        let now_ms = tt.elapsed_ms();
        let elapsed_ms = now_ms.saturating_sub(recv_ms);
        if now_ms > effective_deadline_ms {
            return (tier, Decision::Timeout, false);
        }
        match session.status() {
            FrictionStatus::AutoApproved | FrictionStatus::Approved => {}
            FrictionStatus::Denied {
                request_voice_steer,
            } => {
                return (tier, Decision::Deny, request_voice_steer);
            }
            FrictionStatus::KillSwitch => return (tier, Decision::KillSwitch, false),
            FrictionStatus::TimedOut => return (tier, Decision::Timeout, false),
            FrictionStatus::AwaitingInput => return (tier, Decision::Deny, false),
        }

        let (verdict, owc_delta) = match self.policy.plan_commit_with_elapsed(req, elapsed_ms) {
            Ok(plan) => plan,
            Err(err) => return (tier, rejection_decision(err), false),
        };
        if !self.counter.increment(owc_delta) {
            self.resync_after_commit_failure();
            return (tier, Decision::Deny, false);
        }
        if let Err(err) = self.policy.apply_committed_approval(req, verdict) {
            log::error!("signet-vault: failed to apply spend commit: {:?}", err);
            self.resync_after_commit_failure();
            return (tier, Decision::Deny, false);
        }

        self.policy
            .set_armed(self.hardware.read_hardware_stop_switch_armed());
        if !self.policy.is_armed() {
            return (tier, Decision::KillSwitch, false);
        }
        let committed_ms = tt.elapsed_ms();
        if committed_ms > effective_deadline_ms || committed_ms.saturating_sub(recv_ms) > req.ttl_ms
        {
            return (tier, Decision::Timeout, false);
        }
        (tier, Decision::Allow, false)
    }

    fn handle_challenge(
        &mut self,
        req: ChallengeRequest,
        tt: &ticktimer::Ticktimer,
        recv_ms: u64,
        deadline_ms: u64,
    ) -> SignedReceipt {
        let digest = match (req.kind, &req.eip3009) {
            (ActionKind::X402Payment, Some(intent)) => signing_digest(intent),
            _ => req.action_hash,
        };
        let (effective_tier, decision, request_voice_steer) =
            self.decide(&req, tt, recv_ms, deadline_ms);
        let mut receipt = SignedReceipt {
            v: PROTOCOL_VERSION,
            challenge_id: req.challenge_id,
            effective_tier,
            decision,
            request_voice_steer,
            voice_steer_note: None,
            signed_digest: digest,
            signature: Vec::new(),
            eip3009_signature: None,
            signer_pubkey: self
                .signing_key
                .verifying_key()
                .to_encoded_point(true)
                .as_bytes()
                .to_vec(),
            policy_epoch: self.policy.policy_epoch(),
            cumulative_spent_micro_usdc: self.policy.cumulative_spent_micro_usdc(),
            device_ts_ms: tt.elapsed_ms(),
        };
        if !self.counter_faulted && sign_receipt(&self.signing_key, req.kind, &mut receipt).is_err()
        {
            log::error!("signet-vault: failed to sign receipt");
            receipt.decision = Decision::Deny;
        }
        receipt
    }
}

fn rejection_decision(rejection: PolicyRejection) -> Decision {
    match rejection {
        PolicyRejection::KillSwitchDisarmed => Decision::KillSwitch,
        PolicyRejection::ExpiredChallenge => Decision::Timeout,
        _ => Decision::Deny,
    }
}

fn sign_receipt(
    key: &SigningKey,
    kind: ActionKind,
    receipt: &mut SignedReceipt,
) -> Result<(), k256::ecdsa::Error> {
    if receipt.decision == Decision::KillSwitch {
        return Ok(());
    }

    let authorization = if kind == ActionKind::X402Payment && receipt.decision == Decision::Allow {
        let (sig, recovery_id) = key.sign_prehash_recoverable(&receipt.signed_digest)?;
        // Ethereum's ecrecover accepts recovery values 27 and 28.
        if recovery_id.is_x_reduced() {
            return Err(k256::ecdsa::Error::new());
        }
        let mut authorization = sig.to_bytes().to_vec();
        authorization.push(27 + recovery_id.to_byte());
        Some(authorization)
    } else {
        None
    };
    let digest = canonical_receipt_digest(
        receipt.v,
        &receipt.challenge_id,
        receipt.effective_tier,
        receipt.decision,
        receipt.request_voice_steer,
        receipt.voice_steer_note.as_deref(),
        &receipt.signed_digest,
        authorization.as_deref(),
        receipt.policy_epoch,
        receipt.cumulative_spent_micro_usdc,
        receipt.device_ts_ms,
    );
    let signature: Signature = key.sign_prehash(&digest)?;
    receipt.signature = signature.to_bytes().to_vec();
    receipt.eip3009_signature = authorization;
    Ok(())
}

fn demo_policy_config() -> PolicyConfig {
    PolicyConfig {
        policy_epoch: 2,
        max_cumulative_micro_usdc: signet_proto::oled_scene::DEMO_CAP_MICRO_USDC,
        allowlist: vec![AllowedRecipient::base_usdc(DEFAULT_ALLOWLISTED_RECIPIENT)],
        ..PolicyConfig::default()
    }
}

fn main() -> ! {
    log_server::init_wait().unwrap();
    log::set_max_level(log::LevelFilter::Info);
    log::info!("signet-vault started (PID={})", xous::process::id());

    let xns = xous_names::XousNames::new().unwrap();
    let tt = ticktimer::Ticktimer::new().unwrap();
    #[cfg(feature = "board-dabao")]
    let (signing_key, counter) = {
        let keystore = keystore::Keystore::new(&xns);
        let signing_key = load_or_provision_signing_key(&keystore, &xns);
        (signing_key, SpendCounter { keystore })
    };
    #[cfg(not(feature = "board-dabao"))]
    let (signing_key, counter) = (ephemeral_signing_key(), SpendCounter { ticks: 0 });

    let config = demo_policy_config();
    let (policy, counter_faulted) = counter.read_policy(config);
    let mut vault = Vault {
        signing_key,
        counter,
        policy,
        counter_faulted,
        hardware: Hardware::new(&tt),
    };
    log::info!(
        "signet-vault ready: spent_micro_usdc={}",
        vault.policy.cumulative_spent_micro_usdc()
    );

    // Reserve one name-server connection for comms. The limit is first-come.
    let sid = xns
        .register_name(SERVER_NAME_SIGNET_VAULT, Some(1))
        .expect("signet-vault: failed to register IPC server");
    loop {
        vault.hardware.set_budget(
            vault.policy.cumulative_spent_micro_usdc(),
            vault.policy.config().max_cumulative_micro_usdc,
        );
        vault.hardware.idle_tick(&tt);
        let Some(mut msg) = xous::try_receive_message(sid).expect("signet-vault: IPC poll failed")
        else {
            tt.sleep_ms(5)
                .expect("signet-vault: idle poll delay failed");
            continue;
        };
        let recv_ms = tt.elapsed_ms();
        let Some(opcode) = VaultOpcode::from_usize(msg.body.id()) else {
            continue;
        };
        let xous::Message::MutableBorrow(mem) = &mut msg.body else {
            continue;
        };
        // SAFETY: The kernel lends this mapping exclusively until msg is dropped.
        let mut buf = unsafe { Buffer::from_memory_message_mut(mem) };
        let Ok(mut ex) = buf.to_original::<VaultIpcExchange, _>() else {
            continue;
        };

        let frame = ex
            .payload
            .get(..ex.req_len as usize)
            .and_then(|bytes| serde_json::from_slice::<WireFrame>(bytes).ok());
        let mut display_result = None;
        let response = match (opcode, frame) {
            (VaultOpcode::Ping, Some(WireFrame::Ping(ping))) if ping.v == PROTOCOL_VERSION => {
                serde_json::to_vec(&HeartbeatPong {
                    v: PROTOCOL_VERSION,
                    armed: vault.hardware.read_hardware_stop_switch_armed(),
                    cumulative_spent_micro_usdc: vault.policy.cumulative_spent_micro_usdc(),
                    device_ts_ms: recv_ms,
                })
                .ok()
            }
            (VaultOpcode::EvaluateChallenge, Some(WireFrame::Challenge(req))) => {
                let receipt = vault.handle_challenge(req, &tt, recv_ms, ex.heartbeat_deadline_ms);
                display_result = Some((receipt.decision, receipt.effective_tier));
                serde_json::to_vec(&receipt).ok()
            }
            _ => None,
        };
        ex.ok = false;
        ex.resp_len = 0;
        if let Some(bytes) = response {
            if let Some(dest) = ex.payload.get_mut(..bytes.len()) {
                dest.copy_from_slice(&bytes);
                ex.ok = true;
                ex.resp_len = bytes.len() as u32;
            }
        }
        if buf.replace(ex).is_err() {
            log::error!("signet-vault: could not write IPC response");
        }
        // Release the loan before result drawing, telemetry, or piezo playback.
        drop(buf);
        drop(msg);
        if let Some((decision, tier)) = display_result {
            vault.hardware.set_budget(
                vault.policy.cumulative_spent_micro_usdc(),
                vault.policy.config().max_cumulative_micro_usdc,
            );
            vault.hardware.finish(decision, tier, &tt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::ecdsa::signature::hazmat::PrehashVerifier;
    use k256::ecdsa::{RecoveryId, VerifyingKey};

    #[test]
    fn hardware_epoch_allows_one_hundred_five_cent_runs_then_escalates() {
        let config = demo_policy_config();
        let allowed = config.allowlist[0].clone();
        let mut policy = PolicyState::from_owc_ticks(config, 0);
        policy.set_armed(true);
        for i in 0..=100u8 {
            let intent = signet_proto::Eip3009Intent {
                chain_id: allowed.chain_id,
                token_name: allowed.token_name.clone(),
                token_version: allowed.token_version.clone(),
                verifying_contract: allowed.verifying_contract,
                from: [0x22; 20],
                to: allowed.recipient,
                value_micro_usdc: 50_000,
                valid_after: 0,
                valid_before: 1_800_000_000,
                nonce: [i; 32],
            };
            let req = ChallengeRequest {
                v: PROTOCOL_VERSION,
                challenge_id: format!("quota-{i}"),
                nonce: intent.nonce,
                ts_ms: 0,
                expires_ms: 60_000,
                ttl_ms: 60_000,
                kind: ActionKind::X402Payment,
                host_claimed_tier: RiskTier::T0,
                summary_lines: vec!["PAY $0.05".into()],
                action_hash: signing_digest(&intent),
                confirm_code: None,
                eip3009: Some(intent),
            };
            let (verdict, ticks) = policy.plan_commit_with_elapsed(&req, 0).unwrap();
            if i == 100 {
                assert_eq!(verdict.effective_tier, RiskTier::T3);
                break;
            }
            assert_eq!(verdict.effective_tier, RiskTier::T0);
            assert_eq!(ticks, 5);
            policy.apply_committed_approval(&req, verdict).unwrap();
        }
        assert_eq!(policy.cumulative_spent_micro_usdc(), 5_000_000);
        assert_eq!(policy.policy_epoch(), 2);
        assert_eq!(PolicyConfig::default().policy_epoch, 1);
        assert_eq!(PolicyConfig::default().max_cumulative_micro_usdc, 1_000_000);
    }

    fn unsigned_receipt(decision: Decision) -> SignedReceipt {
        SignedReceipt {
            v: PROTOCOL_VERSION,
            challenge_id: "challenge".into(),
            effective_tier: RiskTier::T0,
            decision,
            request_voice_steer: false,
            voice_steer_note: None,
            signed_digest: [42; 32],
            signature: Vec::new(),
            eip3009_signature: None,
            signer_pubkey: Vec::new(),
            policy_epoch: 1,
            cumulative_spent_micro_usdc: 10_000,
            device_ts_ms: 500,
        }
    }

    #[cfg(not(any(
        feature = "hw-controls",
        feature = "hw-oled",
        feature = "dev-sim-armed"
    )))]
    #[test]
    fn default_hardware_is_disarmed() {
        assert!(!Hardware {
            ui: hardware::UiState::default()
        }
        .read_hardware_stop_switch_armed());
    }

    #[test]
    fn kill_switch_receipt_is_unsigned() {
        let key = SigningKey::from_slice(&[1; 32]).unwrap();
        let mut receipt = unsigned_receipt(Decision::KillSwitch);
        sign_receipt(&key, ActionKind::X402Payment, &mut receipt).unwrap();
        assert!(receipt.signature.is_empty());
        assert_eq!(receipt.eip3009_signature, None);
    }

    #[test]
    fn payment_signature_recovers_vault_key_and_is_bound_to_receipt() {
        let key = SigningKey::from_slice(&[1; 32]).unwrap();
        let mut receipt = unsigned_receipt(Decision::Allow);
        sign_receipt(&key, ActionKind::X402Payment, &mut receipt).unwrap();

        let payment = receipt.eip3009_signature.as_deref().unwrap();
        assert_eq!(payment.len(), 65);
        assert!(matches!(payment[64], 27 | 28));
        let recovered = VerifyingKey::recover_from_prehash(
            &receipt.signed_digest,
            &Signature::from_slice(&payment[..64]).unwrap(),
            RecoveryId::from_byte(payment[64] - 27).unwrap(),
        )
        .unwrap();
        assert_eq!(&recovered, key.verifying_key());

        let digest = |authorization| {
            canonical_receipt_digest(
                receipt.v,
                &receipt.challenge_id,
                receipt.effective_tier,
                receipt.decision,
                receipt.request_voice_steer,
                receipt.voice_steer_note.as_deref(),
                &receipt.signed_digest,
                authorization,
                receipt.policy_epoch,
                receipt.cumulative_spent_micro_usdc,
                receipt.device_ts_ms,
            )
        };
        let signature = Signature::from_slice(&receipt.signature).unwrap();
        assert!(recovered
            .verify_prehash(&digest(Some(payment)), &signature)
            .is_ok());
        assert!(recovered.verify_prehash(&digest(None), &signature).is_err());
    }

    #[cfg(not(feature = "board-dabao"))]
    #[test]
    fn spend_counter_enforces_owc_wear_limit() {
        let mut counter = SpendCounter { ticks: 0 };
        assert!(counter.increment(0));
        assert_eq!(counter.ticks, 0);

        assert!(counter.increment(MAX_OWC_TICKS));
        assert_eq!(counter.ticks, MAX_OWC_TICKS);

        assert!(!counter.increment(1));
        assert_eq!(counter.ticks, MAX_OWC_TICKS);

        assert!(!counter.increment(u32::MAX));
        assert_eq!(counter.ticks, MAX_OWC_TICKS);
    }
}
