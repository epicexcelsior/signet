use signet_proto::{
    canonical_receipt_digest, domain_separator, keccak256, signing_digest, struct_hash, ActionKind,
    AllowedRecipient, ChallengeRequest, Decision, Eip3009Intent, EscalationReason, FrictionInput,
    FrictionSession, FrictionStatus, PolicyConfig, PolicyRejection, PolicyState, RiskTier,
    SignedReceipt, WireFrame, EIP712_DOMAIN_TYPEHASH, MAX_CHALLENGE_TTL_MS, OWC_QUANTUM_MICRO_USDC,
    PROTOCOL_VERSION, TRANSFER_WITH_AUTHORIZATION_TYPEHASH,
};

const FALLBACK_SEED: [u8; 32] = [0x42; 32];

fn hex20(s: &str) -> [u8; 20] {
    let raw = s.strip_prefix("0x").unwrap_or(s);
    hex::decode(raw).unwrap().try_into().unwrap()
}

fn hex32(s: &str) -> [u8; 32] {
    let raw = s.strip_prefix("0x").unwrap_or(s);
    hex::decode(raw).unwrap().try_into().unwrap()
}

fn sample_allowlisted_recipient() -> [u8; 20] {
    hex20("0x1111111111111111111111111111111111111111")
}

fn sample_attacker_recipient() -> [u8; 20] {
    hex20("0xdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef")
}

fn sample_x402_request(
    to: [u8; 20],
    value_micro_usdc: u64,
    nonce_byte: u8,
    host_claimed_tier: RiskTier,
) -> ChallengeRequest {
    let nonce = [nonce_byte; 32];
    let intent = Eip3009Intent {
        chain_id: 8453,
        token_name: "USD Coin".into(),
        token_version: "2".into(),
        verifying_contract: hex20("0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913"),
        from: hex20("0x2222222222222222222222222222222222222222"),
        to,
        value_micro_usdc,
        valid_after: 0,
        valid_before: 1_800_000_000,
        nonce,
    };
    let digest = signing_digest(&intent);
    ChallengeRequest {
        v: PROTOCOL_VERSION,
        challenge_id: format!("chg-{nonce_byte:02x}"),
        nonce,
        ts_ms: 1_765_054_600_000,
        expires_ms: 1_765_054_660_000,
        ttl_ms: 60_000,
        kind: ActionKind::X402Payment,
        host_claimed_tier,
        summary_lines: vec![
            format!("PAY ${:.2} USDC", value_micro_usdc as f64 / 1_000_000.0),
            format!("TO 0x{}", hex::encode(to)),
        ],
        action_hash: digest,
        confirm_code: Some("A7".into()),
        eip3009: Some(intent),
    }
}

fn base_usdc_policy() -> PolicyConfig {
    PolicyConfig {
        allowlist: vec![AllowedRecipient::base_usdc(sample_allowlisted_recipient())],
        ..PolicyConfig::default()
    }
}

#[test]
fn golden_eip712_typehashes_and_base_usdc_domain_separator() {
    assert_eq!(
        keccak256(
            b"EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"
        ),
        EIP712_DOMAIN_TYPEHASH
    );
    assert_eq!(
        keccak256(
            b"TransferWithAuthorization(address from,address to,uint256 value,uint256 validAfter,uint256 validBefore,bytes32 nonce)"
        ),
        TRANSFER_WITH_AUTHORIZATION_TYPEHASH
    );

    // Base Mainnet USDC on-chain DOMAIN_SEPARATOR() golden vector:
    // 0x02fa7265e7c5d81118673727957699e4d68f74cd74b7db77da710fe8a2c7834f
    let intent = Eip3009Intent {
        chain_id: 8453,
        token_name: "USD Coin".into(),
        token_version: "2".into(),
        verifying_contract: hex20("0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913"),
        from: hex20("0x2222222222222222222222222222222222222222"),
        to: sample_allowlisted_recipient(),
        value_micro_usdc: 50_000,
        valid_after: 0,
        valid_before: 1_800_000_000,
        nonce: [0x42; 32],
    };

    let ds = domain_separator(&intent);
    assert_eq!(
        ds,
        hex32("0x02fa7265e7c5d81118673727957699e4d68f74cd74b7db77da710fe8a2c7834f"),
        "Base Mainnet USDC EIP-712 domain separator mismatch"
    );

    // Computed independently with OpenSSL KECCAK-256 over Python-encoded ABI words.
    assert_eq!(
        struct_hash(&intent),
        hex32("ab090ba320d4034dcf8e81f49a1f138e3865912fd0208fde6e27a5918eab6f9c")
    );
    let sd = signing_digest(&intent);
    assert_eq!(
        sd,
        hex32("069bd33755fca368a5d2254ca869ee482ed45597521e6030fcf037c8b2f1147b")
    );

    // Mutating even 1 micro-USDC MUST change signing digest (anti-spoofing).
    let mut tampered = intent.clone();
    tampered.value_micro_usdc += 1;
    assert_ne!(signing_digest(&tampered), sd);
}

#[test]
fn golden_ndjson_wire_roundtrip() {
    let req = sample_x402_request(sample_allowlisted_recipient(), 50_000, 0x01, RiskTier::T0);
    let frame = WireFrame::Challenge(req.clone());
    let encoded = serde_json::to_string(&frame).unwrap();
    assert!(!encoded.contains('\n'), "NDJSON frame must be single-line");
    let decoded: WireFrame = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, frame);

    let mut receipt = SignedReceipt {
        v: PROTOCOL_VERSION,
        challenge_id: req.challenge_id.clone(),
        effective_tier: RiskTier::T0,
        decision: Decision::Allow,
        request_voice_steer: false,
        voice_steer_note: None,
        signed_digest: req.action_hash,
        signature: vec![0xaa; 64],
        eip3009_signature: Some(vec![0xcc; 65]),
        signer_pubkey: vec![0xbb; 32],
        policy_epoch: 1,
        cumulative_spent_micro_usdc: 50_000,
        device_ts_ms: 1_765_054_600_500,
    };
    let r_frame = WireFrame::Receipt(receipt.clone());
    let mut r_json = serde_json::to_value(&r_frame).unwrap();
    assert_eq!(
        r_json["eip3009_signature"],
        format!("0x{}", "cc".repeat(65))
    );
    let r_back: WireFrame = serde_json::from_value(r_json.clone()).unwrap();
    assert_eq!(r_back, r_frame);

    r_json["eip3009_signature"] = serde_json::json!(format!("0x{}", "cc".repeat(64)));
    assert!(serde_json::from_value::<WireFrame>(r_json).is_err());

    receipt.eip3009_signature = None;
    let r_frame = WireFrame::Receipt(receipt);
    let r_json = serde_json::to_value(&r_frame).unwrap();
    assert!(r_json.get("eip3009_signature").is_none());
    assert_eq!(
        serde_json::from_value::<WireFrame>(r_json).unwrap(),
        r_frame
    );
}

#[test]
fn canonical_receipt_digest_binds_decision_note_and_eip3009_signature() {
    let req = sample_x402_request(sample_allowlisted_recipient(), 50_000, 0x01, RiskTier::T0);
    let digest = |decision, note: Option<&str>, signature: Option<&[u8]>| {
        canonical_receipt_digest(
            PROTOCOL_VERSION,
            &req.challenge_id,
            RiskTier::T0,
            decision,
            false,
            note,
            &req.action_hash,
            signature,
            1,
            50_000,
            1_765_054_600_500,
        )
    };
    let signature = [0xcc; 65];
    let allow = digest(Decision::Allow, None, Some(&signature));
    assert_eq!(
        allow,
        hex32("5225ed68ec723e5e95e828d6a5794994d0a2dcac99c5c442d7dc1314450758a2")
    );
    assert_ne!(allow, digest(Decision::Deny, None, Some(&signature)));

    assert_ne!(allow, digest(Decision::Allow, Some(""), Some(&signature)));
    assert_ne!(
        digest(Decision::Deny, Some("Review the amount"), None),
        digest(Decision::Deny, Some("Change the amount"), None)
    );

    assert_ne!(allow, digest(Decision::Allow, None, None));
    assert_ne!(
        digest(Decision::Allow, None, None),
        digest(Decision::Allow, None, Some(&[]))
    );
    let mut altered = signature;
    altered[64] ^= 1;
    assert_ne!(allow, digest(Decision::Allow, None, Some(&altered)));
}

#[test]
fn hostile_tier_spoofing_is_escalated_to_t3_or_t2() {
    let policy = PolicyState::new(base_usdc_policy(), 0);
    let now = 1_765_054_600_100;

    // 1) Host lies and claims T0 for $45.00 to an unknown attacker -> forced T3!
    let trap = sample_x402_request(sample_attacker_recipient(), 45_000_000, 0x99, RiskTier::T0);
    let v_trap = policy.evaluate(&trap, now).unwrap();
    assert_eq!(v_trap.effective_tier, RiskTier::T3);
    assert_eq!(v_trap.reason, EscalationReason::UnknownRecipient);

    // 2) Host claims T0 for $0.25 to allowlisted recipient (> $0.10 per-call cap) -> forced T2!
    let over_call =
        sample_x402_request(sample_allowlisted_recipient(), 250_000, 0x98, RiskTier::T0);
    let v_over = policy.evaluate(&over_call, now).unwrap();
    assert_eq!(v_over.effective_tier, RiskTier::T2);
    assert_eq!(v_over.reason, EscalationReason::PerCallCapExceeded);

    // 3) Host claims T2 for $0.05 to allowlisted recipient -> never downgraded below host claim!
    let high_claim =
        sample_x402_request(sample_allowlisted_recipient(), 50_000, 0x97, RiskTier::T2);
    let v_high = policy.evaluate(&high_claim, now).unwrap();
    assert_eq!(v_high.effective_tier, RiskTier::T2);
}

#[test]
fn allowlist_binds_the_entire_eip712_domain() {
    let policy = PolicyState::new(base_usdc_policy(), 0);
    let request = sample_x402_request(sample_allowlisted_recipient(), 50_000, 1, RiskTier::T0);
    assert_eq!(
        policy
            .evaluate(&request, request.ts_ms)
            .unwrap()
            .effective_tier,
        RiskTier::T0
    );

    let intent = request.eip3009.as_ref().unwrap();
    let mismatches = [
        Eip3009Intent {
            chain_id: 84_532,
            ..intent.clone()
        },
        Eip3009Intent {
            verifying_contract: [0x11; 20],
            ..intent.clone()
        },
        Eip3009Intent {
            token_name: "USDC".into(),
            ..intent.clone()
        },
        Eip3009Intent {
            token_version: "1".into(),
            ..intent.clone()
        },
    ];
    for mismatch in mismatches {
        let changed = ChallengeRequest {
            action_hash: signing_digest(&mismatch),
            eip3009: Some(mismatch),
            ..request.clone()
        };
        let verdict = policy.evaluate(&changed, changed.ts_ms).unwrap();
        assert_eq!(verdict.effective_tier, RiskTier::T3);
        assert_eq!(verdict.reason, EscalationReason::UnknownRecipient);
    }
}

#[test]
fn monotonic_quota_exhaustion_and_owc_ticks() {
    let mut policy = PolicyState::new(base_usdc_policy(), 0);
    let now = 1_765_054_600_100;

    // 20 payments of $0.05 ($1.00 total) all auto-sign at T0.
    let mut total_owc_ticks = 0u32;
    for i in 1u8..=20 {
        let req = sample_x402_request(sample_allowlisted_recipient(), 50_000, i, RiskTier::T0);
        let (verdict, owc_delta) = policy.commit_approval(&req, now).unwrap();
        assert_eq!(verdict.effective_tier, RiskTier::T0);
        assert_eq!(owc_delta, 5); // $0.05 = 5 x $0.01 OWC quanta
        total_owc_ticks += owc_delta;
    }
    assert_eq!(policy.cumulative_spent_micro_usdc(), 1_000_000);
    assert_eq!(total_owc_ticks, 100);

    // 21st payment of $0.05 breaches $1.00 cumulative cap -> forced T3!
    let req21 = sample_x402_request(sample_allowlisted_recipient(), 50_000, 21, RiskTier::T0);
    let verdict21 = policy.evaluate(&req21, now).unwrap();
    assert_eq!(verdict21.effective_tier, RiskTier::T3);
    assert_eq!(verdict21.reason, EscalationReason::CumulativeQuotaExceeded);

    // Reconstructing PolicyState from hardware OWC after reboot preserves quota exhaustion!
    let rebooted = PolicyState::from_owc_ticks(policy.config().clone(), total_owc_ticks);
    assert_eq!(rebooted.cumulative_spent_micro_usdc(), 1_000_000);
    let verdict_after_reboot = rebooted.evaluate(&req21, now).unwrap();
    assert_eq!(verdict_after_reboot.effective_tier, RiskTier::T3);
    assert_eq!(
        verdict_after_reboot.reason,
        EscalationReason::CumulativeQuotaExceeded
    );
}

#[test]
fn owc_delta_overflow_leaves_spend_and_replay_state_unchanged() {
    let max_spend = u64::from(u32::MAX) * OWC_QUANTUM_MICRO_USDC;
    assert_eq!(PolicyState::owc_ticks_delta(0, max_spend), Ok(u32::MAX));
    let too_large = max_spend + 1;
    assert_eq!(
        PolicyState::owc_ticks_delta(0, too_large),
        Err(PolicyRejection::OwcOverflow)
    );

    let req = sample_x402_request(sample_allowlisted_recipient(), too_large, 1, RiskTier::T0);
    let mut policy = PolicyState::new(base_usdc_policy(), 0);
    assert_eq!(
        policy.plan_commit(&req, req.ts_ms),
        Err(PolicyRejection::OwcOverflow)
    );
    assert_eq!(
        policy.commit_approval(&req, req.ts_ms),
        Err(PolicyRejection::OwcOverflow)
    );
    assert_eq!(policy.cumulative_spent_micro_usdc(), 0);
    assert!(policy.evaluate(&req, req.ts_ms).is_ok());
}

#[test]
fn planned_approval_records_spend_and_nonce_only_when_applied() {
    let mut policy = PolicyState::new(base_usdc_policy(), 0);
    let req = sample_x402_request(sample_allowlisted_recipient(), 50_001, 1, RiskTier::T0);
    let later = sample_x402_request(sample_allowlisted_recipient(), 50_002, 2, RiskTier::T0);
    let (verdict, ticks) = policy.plan_commit(&req, req.ts_ms).unwrap();
    let (stale, _) = policy.plan_commit(&later, later.ts_ms).unwrap();
    assert_eq!(ticks, 6);
    assert_eq!(policy.cumulative_spent_micro_usdc(), 0);
    assert_eq!(policy.plan_commit(&req, req.ts_ms), Ok((verdict, ticks)));

    policy.apply_committed_approval(&req, verdict).unwrap();
    assert_eq!(policy.cumulative_spent_micro_usdc(), 50_001);
    assert_eq!(
        policy.apply_committed_approval(&req, verdict),
        Err(PolicyRejection::ReplayNonce)
    );
    assert_eq!(
        policy.apply_committed_approval(&later, stale),
        Err(PolicyRejection::StaleCommitPlan)
    );
    assert_eq!(policy.cumulative_spent_micro_usdc(), 50_001);

    let (fresh, ticks) = policy.plan_commit(&later, later.ts_ms).unwrap();
    assert_eq!(ticks, 5);
    policy.apply_committed_approval(&later, fresh).unwrap();
    assert_eq!(policy.cumulative_spent_micro_usdc(), 100_003);
}

#[test]
fn relative_ttl_is_bounded_and_independent_of_wall_clock_expiry() {
    let policy = PolicyState::new(base_usdc_policy(), 0);
    let mut req = sample_x402_request(sample_allowlisted_recipient(), 50_000, 1, RiskTier::T0);
    req.ttl_ms = MAX_CHALLENGE_TTL_MS;
    assert!(policy.evaluate(&req, req.expires_ms).is_ok());
    assert!(policy.evaluate_with_elapsed(&req, req.ttl_ms).is_ok());
    assert!(policy.plan_commit_with_elapsed(&req, req.ttl_ms).is_ok());
    assert_eq!(
        policy.plan_commit_with_elapsed(&req, req.ttl_ms + 1),
        Err(PolicyRejection::ExpiredChallenge)
    );
    assert_eq!(
        policy.evaluate(&req, req.expires_ms + 1),
        Err(PolicyRejection::ExpiredChallenge)
    );

    req.ttl_ms += 1;
    assert_eq!(
        policy.evaluate(&req, req.ts_ms),
        Err(PolicyRejection::InvalidTtl)
    );
    assert_eq!(
        policy.evaluate_with_elapsed(&req, 0),
        Err(PolicyRejection::InvalidTtl)
    );

    let mut legacy = serde_json::to_value(req).unwrap();
    legacy.as_object_mut().unwrap().remove("ttl_ms");
    let legacy: ChallengeRequest = serde_json::from_value(legacy).unwrap();
    assert_eq!(legacy.ttl_ms, 0);
    assert!(policy.evaluate(&legacy, legacy.ts_ms).is_ok());
    assert_eq!(
        policy.evaluate_with_elapsed(&legacy, 1),
        Err(PolicyRejection::ExpiredChallenge)
    );
}

#[test]
fn replay_nonce_expiry_and_stop_switch_fail_closed() {
    let mut policy = PolicyState::new(base_usdc_policy(), 0);
    let now = 1_765_054_600_100;

    let req = sample_x402_request(sample_allowlisted_recipient(), 50_000, 0x77, RiskTier::T0);
    policy.commit_approval(&req, now).unwrap();

    // Replay of identical nonce MUST fail.
    assert_eq!(
        policy.evaluate(&req, now),
        Err(PolicyRejection::ReplayNonce)
    );

    // Expired challenge MUST fail.
    let fresh = sample_x402_request(sample_allowlisted_recipient(), 50_000, 0x78, RiskTier::T0);
    assert_eq!(
        policy.evaluate(&fresh, fresh.expires_ms + 1),
        Err(PolicyRejection::ExpiredChallenge)
    );

    // Physical stop-switch disarmed MUST fail-closed even for T0.
    policy.set_armed(false);
    assert_eq!(
        policy.evaluate(&fresh, now),
        Err(PolicyRejection::KillSwitchDisarmed)
    );
}

#[test]
fn friction_fsm_enforces_t0_t1_t2_t3_and_kill_switch() {
    // T0: auto-approves if armed; kill-switches if disarmed.
    let mut t0 = FrictionSession::new(RiskTier::T0, true, 1, None, &FALLBACK_SEED);
    assert_eq!(t0.status(), FrictionStatus::AutoApproved);
    assert_eq!(
        t0.handle_input(FrictionInput::SetArmed(false)),
        FrictionStatus::KillSwitch
    );
    assert_eq!(
        FrictionSession::new(RiskTier::T0, false, 1, None, &FALLBACK_SEED).status(),
        FrictionStatus::KillSwitch
    );

    // T1: single PressOk approves.
    let mut t1 = FrictionSession::new(RiskTier::T1, true, 2, None, &FALLBACK_SEED);
    assert_eq!(t1.status(), FrictionStatus::AwaitingInput);
    assert_eq!(
        t1.handle_input(FrictionInput::PressOk),
        FrictionStatus::Approved
    );

    // T2: locks OK until all 3 lines scrolled, AND requires HoldOk (short tap ignored).
    let mut t2 = FrictionSession::new(RiskTier::T2, true, 3, None, &FALLBACK_SEED);
    assert_eq!(
        t2.handle_input(FrictionInput::HoldOk),
        FrictionStatus::AwaitingInput
    );
    t2.handle_input(FrictionInput::RotaryDelta(127));
    assert_eq!(t2.scroll_pos(), 1);
    assert!(!t2.scrolled_to_end());
    assert_eq!(
        t2.handle_input(FrictionInput::HoldOk),
        FrictionStatus::AwaitingInput
    );
    t2.handle_input(FrictionInput::RotaryDelta(1)); // line 2 (end)
    assert!(t2.scrolled_to_end());
    assert_eq!(
        t2.handle_input(FrictionInput::PressOk),
        FrictionStatus::AwaitingInput
    );
    assert_eq!(
        t2.handle_input(FrictionInput::HoldOk),
        FrictionStatus::Approved
    );

    // T3: requires armed + full scroll + matching 2-char confirm code "B4".
    let mut t3 = FrictionSession::new(RiskTier::T3, true, 4, Some("B4"), &FALLBACK_SEED);
    t3.handle_input(FrictionInput::RotaryDelta(127));
    assert_eq!(t3.scroll_pos(), 1);
    t3.handle_input(FrictionInput::RotaryDelta(1));
    assert_eq!(t3.scroll_pos(), 2);
    t3.handle_input(FrictionInput::RotaryDelta(-128));
    assert_eq!(t3.scroll_pos(), 1);
    t3.handle_input(FrictionInput::RotaryDelta(1));
    assert!(!t3.scrolled_to_end());
    t3.handle_input(FrictionInput::PressOk);
    assert_eq!(t3.dial_index(), 0);
    t3.handle_input(FrictionInput::RotaryDelta(1));
    assert!(t3.scrolled_to_end());

    // Wrong code ("00") must NOT approve and must reset dial_index.
    t3.handle_input(FrictionInput::PressOk); // locks '0'
    t3.handle_input(FrictionInput::PressOk); // locks '0'
    assert_eq!(
        t3.handle_input(FrictionInput::PressOk),
        FrictionStatus::AwaitingInput
    );
    assert_eq!(t3.wrong_code_attempts(), 1);
    assert_eq!(t3.dial_index(), 0);

    // Now dial 'B' (index 11) -> PressOk, then dial '4' (from 11 -> 4 is -7 ticks) -> PressOk -> PressOk!
    t3.handle_input(FrictionInput::RotaryDelta(11));
    assert_eq!(t3.current_dial_char(), 'B');
    t3.handle_input(FrictionInput::PressOk);
    t3.handle_input(FrictionInput::RotaryDelta(-7));
    assert_eq!(t3.current_dial_char(), '4');
    t3.handle_input(FrictionInput::PressOk);
    assert_eq!(
        t3.handle_input(FrictionInput::PressOk),
        FrictionStatus::Approved
    );
    assert_eq!(
        t3.handle_input(FrictionInput::SetArmed(false)),
        FrictionStatus::Approved
    );

    // T3 DENY + Speak-to-Steer works immediately without scrolling.
    let mut t3_deny = FrictionSession::new(RiskTier::T3, true, 4, Some("F9"), &FALLBACK_SEED);
    assert_eq!(
        t3_deny.handle_input(FrictionInput::PressDenyVoiceSteer),
        FrictionStatus::Denied {
            request_voice_steer: true
        }
    );
    assert_eq!(
        t3_deny.handle_input(FrictionInput::SetArmed(false)),
        FrictionStatus::Denied {
            request_voice_steer: true
        }
    );

    let mut t3_timeout = FrictionSession::new(RiskTier::T3, true, 4, Some("F9"), &FALLBACK_SEED);
    assert_eq!(
        t3_timeout.handle_input(FrictionInput::TickTimeout),
        FrictionStatus::TimedOut
    );
    assert_eq!(
        t3_timeout.handle_input(FrictionInput::SetArmed(false)),
        FrictionStatus::TimedOut
    );

    // T3 physical stop-switch pulled mid-session -> immediate KillSwitch.
    let mut t3_kill = FrictionSession::new(RiskTier::T3, true, 4, Some("F9"), &FALLBACK_SEED);
    t3_kill.handle_input(FrictionInput::RotaryDelta(1));
    assert_eq!(
        t3_kill.handle_input(FrictionInput::SetArmed(false)),
        FrictionStatus::KillSwitch
    );
}

#[test]
fn t3_accepts_only_exact_uppercase_hex_and_derives_fallback_from_seed() {
    for invalid in [
        None,
        Some("b4"),
        Some("B4C"),
        Some("G4"),
        Some("B"),
        Some("É"),
    ] {
        let session = FrictionSession::new(RiskTier::T3, true, 2, invalid, &FALLBACK_SEED);
        assert_eq!(session.confirm_code(), *b"18", "invalid code: {invalid:?}");
    }
    let valid = FrictionSession::new(RiskTier::T3, true, 2, Some("B4"), &FALLBACK_SEED);
    assert_eq!(valid.confirm_code(), *b"B4");
    let other_seed = FrictionSession::new(RiskTier::T3, true, 2, None, &[0; 32]);
    assert_eq!(other_seed.confirm_code(), *b"29");
}
