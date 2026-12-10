use std::path::Path;

use rusqlite::types::FromSql;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use sha2::{Digest, Sha256};
use signet_proto::{
    ActionKind, ChallengeRequest, Decision, RiskTier, SignedReceipt, PROTOCOL_VERSION,
};

use crate::crypto::verify_receipt;

const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone)]
pub struct AuditVerifyReport {
    pub total_rows: usize,
    pub head_hash: String,
}

pub struct AuditLog {
    conn: Connection,
}

impl AuditLog {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| format!("failed to open sqlite db: {e}"))?;
        Self::init_schema(conn)
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("failed to open in-memory sqlite db: {e}"))?;
        Self::init_schema(conn)
    }

    fn init_schema(mut conn: Connection) -> Result<Self, String> {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("failed to initialize audit transaction: {e}"))?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS audit_log (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    protocol_version INTEGER NOT NULL,
                    challenge_id TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    host_claimed_tier TEXT NOT NULL,
                    effective_tier TEXT NOT NULL,
                    decision TEXT NOT NULL,
                    request_voice_steer INTEGER NOT NULL CHECK (request_voice_steer IN (0, 1)),
                    voice_steer_note TEXT,
                    signed_digest_hex TEXT NOT NULL,
                    signature_hex TEXT NOT NULL,
                    eip3009_signature_hex TEXT,
                    signer_pubkey_hex TEXT NOT NULL,
                    policy_epoch INTEGER NOT NULL,
                    cumulative_spent_micro_usdc INTEGER NOT NULL,
                    device_ts_ms INTEGER NOT NULL,
                    prev_hash TEXT NOT NULL,
                    entry_hash TEXT NOT NULL
                );",
        )
        .map_err(|e| format!("schema init failed: {e}"))?;

        // Old receipts signed a different digest. Preserve populated legacy logs verbatim.
        let has_new_schema: bool = tx
            .query_row(
                "SELECT count(*) = 2 FROM pragma_table_info('audit_log')
                 WHERE name IN ('protocol_version', 'eip3009_signature_hex')",
                [],
                |row| row.get(0),
            )
            .map_err(|e| format!("failed to inspect audit schema: {e}"))?;
        if !has_new_schema {
            let has_rows: bool = tx
                .query_row("SELECT EXISTS (SELECT 1 FROM audit_log)", [], |row| {
                    row.get(0)
                })
                .map_err(|e| format!("failed to inspect legacy audit log: {e}"))?;
            if has_rows {
                return Err("legacy audit log uses an older receipt format; preserve it and select a new database".into());
            }
            tx.execute_batch(
                "ALTER TABLE audit_log ADD COLUMN protocol_version INTEGER NOT NULL DEFAULT 1;
                 ALTER TABLE audit_log ADD COLUMN eip3009_signature_hex TEXT;",
            )
            .map_err(|e| format!("failed to update empty legacy audit schema: {e}"))?;
        }
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS gateway_events (
                challenge_id TEXT PRIMARY KEY,
                action_hash TEXT NOT NULL,
                decision TEXT NOT NULL,
                verified INTEGER NOT NULL,
                reason TEXT NOT NULL
            );",
        )
        .map_err(|e| format!("gateway event schema: {e}"))?;
        tx.commit()
            .map_err(|e| format!("schema commit failed: {e}"))?;
        Ok(Self { conn })
    }

    /// Host observations include unsigned hardware rejections and transport errors.
    /// The unique challenge ID also consumes an authorization before its side effect.
    /// These observations are not hardware-signed receipts; verify_chain checks audit_log.
    pub fn append_gateway_event(
        &self,
        req: &ChallengeRequest,
        decision: &str,
        verified: bool,
        reason: &str,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO gateway_events (challenge_id, action_hash, decision, verified, reason)
             VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    req.challenge_id,
                    hex::encode(req.action_hash),
                    decision,
                    verified,
                    reason
                ],
            )
            .map_err(|e| {
                format!("cannot record/consume gateway challenge (possible replay): {e}")
            })?;
        Ok(())
    }

    pub fn append(
        &self,
        req: &ChallengeRequest,
        receipt: &SignedReceipt,
    ) -> Result<String, String> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
            .map_err(|e| format!("failed to begin audit append: {e}"))?;
        let prev_hash: String = tx
            .query_row(
                "SELECT entry_hash FROM audit_log ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("failed to read audit head: {e}"))?
            .unwrap_or_else(|| GENESIS_HASH.to_string());
        let cumulative_spent = i64::try_from(receipt.cumulative_spent_micro_usdc)
            .map_err(|_| "cumulative spend exceeds SQLite integer range")?;
        let device_ts = i64::try_from(receipt.device_ts_ms)
            .map_err(|_| "device timestamp exceeds SQLite integer range")?;
        let kind_str = match req.kind {
            ActionKind::ToolCall => "tool_call",
            ActionKind::X402Payment => "x402_payment",
        };
        let signed_digest_hex = hex::encode(receipt.signed_digest);
        let signature_hex = hex::encode(&receipt.signature);
        let eip3009_signature_hex = receipt.eip3009_signature.as_ref().map(hex::encode);
        let signer_pubkey_hex = hex::encode(&receipt.signer_pubkey);

        let entry_hash = compute_entry_hash(
            &prev_hash,
            receipt.v,
            &receipt.challenge_id,
            kind_str,
            req.host_claimed_tier.as_str(),
            receipt.effective_tier.as_str(),
            receipt.decision.as_str(),
            receipt.request_voice_steer,
            receipt.voice_steer_note.as_deref(),
            &signed_digest_hex,
            &signature_hex,
            eip3009_signature_hex.as_deref(),
            &signer_pubkey_hex,
            receipt.policy_epoch,
            receipt.cumulative_spent_micro_usdc,
            receipt.device_ts_ms,
        );

        tx.execute(
                "INSERT INTO audit_log (
                    protocol_version, challenge_id, kind, host_claimed_tier, effective_tier, decision,
                    request_voice_steer, voice_steer_note, signed_digest_hex,
                    signature_hex, eip3009_signature_hex, signer_pubkey_hex, policy_epoch,
                    cumulative_spent_micro_usdc, device_ts_ms, prev_hash, entry_hash
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    receipt.v,
                    receipt.challenge_id,
                    kind_str,
                    req.host_claimed_tier.as_str(),
                    receipt.effective_tier.as_str(),
                    receipt.decision.as_str(),
                    i64::from(receipt.request_voice_steer),
                    receipt.voice_steer_note,
                    signed_digest_hex,
                    signature_hex,
                    eip3009_signature_hex,
                    signer_pubkey_hex,
                    i64::from(receipt.policy_epoch),
                    cumulative_spent,
                    device_ts,
                    prev_hash,
                    entry_hash,
                ],
            )
            .map_err(|e| format!("insert failed: {e}"))?;

        tx.commit()
            .map_err(|e| format!("audit append commit failed: {e}"))?;
        Ok(entry_hash)
    }

    /// Verifies EVERY hash-chain link and EVERY cryptographic signature in `audit_log`.
    pub fn verify_chain(
        &self,
        expected_pubkey: Option<&[u8]>,
        expected_head: Option<&str>,
        expected_min_rows: Option<usize>,
    ) -> Result<AuditVerifyReport, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, challenge_id, kind, host_claimed_tier, effective_tier, decision,
                        request_voice_steer, voice_steer_note, signed_digest_hex,
                        signature_hex, signer_pubkey_hex, policy_epoch,
                        cumulative_spent_micro_usdc, device_ts_ms, prev_hash, entry_hash,
                        protocol_version, eip3009_signature_hex
                 FROM audit_log ORDER BY id ASC",
            )
            .map_err(|e| format!("prepare failed: {e}"))?;

        let mut rows = stmt.query([]).map_err(|e| format!("query failed: {e}"))?;
        let mut expected_prev = GENESIS_HASH.to_string();
        let mut count = 0usize;

        while let Some(row) = rows.next().map_err(|e| format!("row err: {e}"))? {
            let id: i64 = read_field(row, "id")?;
            let challenge_id: String = read_field(row, "challenge_id")?;
            let kind: String = read_field(row, "kind")?;
            let host_claimed_tier: String = read_field(row, "host_claimed_tier")?;
            let effective_tier_str: String = read_field(row, "effective_tier")?;
            let decision_str: String = read_field(row, "decision")?;
            let request_voice_steer: i64 = read_field(row, "request_voice_steer")?;
            let voice_steer_note: Option<String> = read_field(row, "voice_steer_note")?;
            let signed_digest_hex: String = read_field(row, "signed_digest_hex")?;
            let signature_hex: String = read_field(row, "signature_hex")?;
            let signer_pubkey_hex: String = read_field(row, "signer_pubkey_hex")?;
            let policy_epoch: i64 = read_field(row, "policy_epoch")?;
            let cumulative_spent: i64 = read_field(row, "cumulative_spent_micro_usdc")?;
            let device_ts_ms: i64 = read_field(row, "device_ts_ms")?;
            let prev_hash: String = read_field(row, "prev_hash")?;
            let stored_entry_hash: String = read_field(row, "entry_hash")?;
            let protocol_version: i64 = read_field(row, "protocol_version")?;
            let eip3009_signature_hex: Option<String> = read_field(row, "eip3009_signature_hex")?;

            let protocol_version = u8::try_from(protocol_version)
                .map_err(|_| format!("row {id} invalid protocol_version"))?;
            if protocol_version != PROTOCOL_VERSION {
                return Err(format!(
                    "row {id} unsupported protocol_version {protocol_version}"
                ));
            }
            let request_voice_steer = match request_voice_steer {
                0 => false,
                1 => true,
                _ => return Err(format!("row {id} invalid request_voice_steer")),
            };
            let policy_epoch = u32::try_from(policy_epoch)
                .map_err(|_| format!("row {id} invalid policy_epoch"))?;
            let cumulative_spent = u64::try_from(cumulative_spent)
                .map_err(|_| format!("row {id} invalid cumulative spend"))?;
            let device_ts_ms = u64::try_from(device_ts_ms)
                .map_err(|_| format!("row {id} invalid device timestamp"))?;

            if prev_hash != expected_prev {
                return Err(format!(
                    "hash-chain broken at row {id}: expected prev_hash={expected_prev}, got {prev_hash}"
                ));
            }

            let recomputed = compute_entry_hash(
                &prev_hash,
                protocol_version,
                &challenge_id,
                &kind,
                &host_claimed_tier,
                &effective_tier_str,
                &decision_str,
                request_voice_steer,
                voice_steer_note.as_deref(),
                &signed_digest_hex,
                &signature_hex,
                eip3009_signature_hex.as_deref(),
                &signer_pubkey_hex,
                policy_epoch,
                cumulative_spent,
                device_ts_ms,
            );
            if recomputed != stored_entry_hash {
                return Err(format!(
                    "row {id} tampered: recomputed entry_hash={recomputed}, stored={stored_entry_hash}"
                ));
            }

            // Reconstruct receipt and verify cryptographic signature.
            let signed_digest: [u8; 32] = hex::decode(&signed_digest_hex)
                .map_err(|e| format!("row {id} bad digest hex: {e}"))?
                .try_into()
                .map_err(|_| format!("row {id} digest not 32 bytes"))?;
            let signature =
                hex::decode(&signature_hex).map_err(|e| format!("row {id} bad sig hex: {e}"))?;
            let signer_pubkey = hex::decode(&signer_pubkey_hex)
                .map_err(|e| format!("row {id} bad pubkey hex: {e}"))?;

            let receipt = SignedReceipt {
                v: protocol_version,
                challenge_id,
                effective_tier: parse_tier(&effective_tier_str)?,
                decision: parse_decision(&decision_str)?,
                request_voice_steer,
                voice_steer_note,
                signed_digest,
                signature,
                eip3009_signature: eip3009_signature_hex
                    .map(hex::decode)
                    .transpose()
                    .map_err(|e| format!("row {id} bad EIP-3009 signature hex: {e}"))?,
                signer_pubkey,
                policy_epoch,
                cumulative_spent_micro_usdc: cumulative_spent,
                device_ts_ms,
            };
            verify_receipt(&receipt, expected_pubkey)
                .map_err(|e| format!("row {id} signature verification failed: {e}"))?;

            expected_prev = stored_entry_hash;
            count += 1;
        }

        if let Some(head) = expected_head {
            if expected_prev != head {
                return Err(format!(
                    "audit head mismatch: expected {head}, got {expected_prev}"
                ));
            }
        }
        if let Some(min_rows) = expected_min_rows {
            if count < min_rows {
                return Err(format!(
                    "audit row count {count} is below expected minimum {min_rows}"
                ));
            }
        }
        Ok(AuditVerifyReport {
            total_rows: count,
            head_hash: expected_prev,
        })
    }

    /// Exposes underlying connection for tamper-detection tests.
    pub fn raw_connection(&self) -> &Connection {
        &self.conn
    }
}

fn read_field<T: FromSql>(row: &Row<'_>, name: &str) -> Result<T, String> {
    row.get(name)
        .map_err(|e| format!("invalid audit field {name}: {e}"))
}

#[allow(clippy::too_many_arguments)]
fn compute_entry_hash(
    prev_hash: &str,
    protocol_version: u8,
    challenge_id: &str,
    kind: &str,
    host_claimed_tier: &str,
    effective_tier: &str,
    decision: &str,
    request_voice_steer: bool,
    voice_steer_note: Option<&str>,
    signed_digest_hex: &str,
    signature_hex: &str,
    eip3009_signature_hex: Option<&str>,
    signer_pubkey_hex: &str,
    policy_epoch: u32,
    cumulative_spent_micro_usdc: u64,
    device_ts_ms: u64,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"SIGNET_AUDIT_V2");
    hasher.update([protocol_version, u8::from(request_voice_steer)]);
    hasher.update(policy_epoch.to_be_bytes());
    hasher.update(cumulative_spent_micro_usdc.to_be_bytes());
    hasher.update(device_ts_ms.to_be_bytes());
    for field in [
        prev_hash,
        challenge_id,
        kind,
        host_claimed_tier,
        effective_tier,
        decision,
        signed_digest_hex,
        signature_hex,
        signer_pubkey_hex,
    ] {
        hash_text(&mut hasher, field);
    }
    for field in [voice_steer_note, eip3009_signature_hex] {
        hasher.update([u8::from(field.is_some())]);
        if let Some(field) = field {
            hash_text(&mut hasher, field);
        }
    }
    hex::encode(hasher.finalize())
}

fn hash_text(hasher: &mut Sha256, value: &str) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value.as_bytes());
}

fn parse_tier(s: &str) -> Result<RiskTier, String> {
    match s {
        "T0" => Ok(RiskTier::T0),
        "T1" => Ok(RiskTier::T1),
        "T2" => Ok(RiskTier::T2),
        "T3" => Ok(RiskTier::T3),
        other => Err(format!("unknown risk tier: {other}")),
    }
}

fn parse_decision(s: &str) -> Result<Decision, String> {
    match s {
        "ALLOW" => Ok(Decision::Allow),
        "DENY" => Ok(Decision::Deny),
        "KILL_SWITCH" => Ok(Decision::KillSwitch),
        "TIMEOUT" => Ok(Decision::Timeout),
        other => Err(format!("unknown decision: {other}")),
    }
}
