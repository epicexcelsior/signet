//! Offline Legacy transaction construction with a receipt-gated Ed25519 signer.
use crate::{
    audit::AuditLog,
    gateway::{authorize_receipt, challenge, request_receipt},
    live_env::{
        host_file_metadata, https_request_with_timeout, open_host_file, DEFAULT_SOLANA_RPC,
    },
    transport::SignetTransport,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use signet_proto::{ChallengeRequest, RiskTier, SignedReceipt};
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    time::{Duration, Instant},
};

pub const DEVNET_USDC: &str = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";
const TOKEN: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const ASSOCIATED: &str = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";
const DEVNET_GENESIS_HASH: &str = "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG";
const DEFAULT_RPC_TIMEOUT: Duration = Duration::from_secs(25);
const CONFIRMATION_WAIT_SECS: u64 = 45;

pub fn decode32(value: &str) -> Result<[u8; 32], String> {
    if value.len() > 44 || value.is_empty() {
        return Err("invalid base58 32-byte value".into());
    }
    bs58::decode(value)
        .into_vec()
        .map_err(|e| format!("base58: {e}"))?
        .try_into()
        .map_err(|_| "base58 value must decode to exactly 32 bytes".into())
}
pub fn public_key(value: &str) -> Result<[u8; 32], String> {
    let key = decode32(value)?;
    let vk =
        VerifyingKey::from_bytes(&key).map_err(|e| format!("invalid Ed25519 public key: {e}"))?;
    if vk.is_weak() {
        return Err("weak Ed25519 public key".into());
    }
    Ok(key)
}
pub fn read_sender(path: &Path) -> Result<[u8; 32], String> {
    crate::playground::validate_state_file(path)?;
    let value = fs::read_to_string(path)
        .map_err(|e| format!("read public sender sidecar '{}': {e}", path.display()))?;
    public_key(value.trim())
}

pub fn validate_host_keypair_file(path: &Path) -> Result<(), String> {
    let metadata = host_file_metadata(path).map_err(|e| format!("validate Solana keypair: {e}"))?;
    validate_keypair_mode(&metadata)
}

fn validate_keypair_mode(metadata: &fs::Metadata) -> Result<(), String> {
    if metadata.permissions().mode() & 0o7777 != 0o600 {
        return Err("Solana keypair must be a private regular file (mode 0600)".into());
    }
    Ok(())
}

fn read_public_sender(file: fs::File) -> Result<[u8; 32], String> {
    let mut value = String::new();
    file.take(129)
        .read_to_string(&mut value)
        .map_err(|e| format!("read public Solana sender: {e}"))?;
    if value.len() > 128 {
        return Err("public Solana sender sidecar exceeds 128 bytes".into());
    }
    public_key(value.trim())
}

pub fn read_sender_any(path: &Path) -> Result<[u8; 32], String> {
    read_public_sender(
        open_host_file(path).map_err(|e| format!("open public Solana sender sidecar: {e}"))?,
    )
}

/// Read only the public sidecar. Reject aliases of the secret before reading.
pub fn read_keypair_sender(keypair: &Path) -> Result<[u8; 32], String> {
    let key = host_file_metadata(keypair).map_err(|e| format!("validate Solana keypair: {e}"))?;
    validate_keypair_mode(&key)?;
    let sidecar = keypair.with_extension("pub");
    let hint = || {
        format!(
            "provide a public sender in {} or pass --sender on the host",
            sidecar.display()
        )
    };
    let same_file =
        |metadata: &fs::Metadata| key.dev() == metadata.dev() && key.ino() == metadata.ino();
    let public = host_file_metadata(&sidecar).map_err(|e| format!("{}: {e}", hint()))?;
    if same_file(&public) {
        return Err(format!(
            "Solana sidecar aliases the private key; {}",
            hint()
        ));
    }
    let file = open_host_file(&sidecar).map_err(|e| format!("{}: {e}", hint()))?;
    if same_file(&file.metadata().map_err(|e| e.to_string())?) {
        return Err(format!(
            "Solana sidecar aliases the private key; {}",
            hint()
        ));
    }
    read_public_sender(file)
}

/// Exact unsigned decimal conversion. Reject signs, exponent syntax, whitespace and dust.
pub fn parse_amount(value: &str, decimals: u32) -> Result<u64, String> {
    if value.len() > 40 {
        return Err("amount too long".into());
    }
    let (whole, fraction) = value
        .split_once('.')
        .map_or((value, None), |(w, f)| (w, Some(f)));
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return Err("invalid decimal amount".into());
    }
    let fraction = fraction.unwrap_or("");
    if value.ends_with('.')
        || fraction.len() > decimals as usize
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("invalid precision for asset".into());
    }
    let scale = 10u64.checked_pow(decimals).ok_or("unsupported precision")?;
    let whole: u64 = whole.parse().map_err(|_| "amount overflow")?;
    let frac: u64 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().map_err(|_| "fraction overflow")?
    };
    let units = whole
        .checked_mul(scale)
        .and_then(|v| v.checked_add(frac * 10u64.pow(decimals - fraction.len() as u32)))
        .ok_or("amount overflow")?;
    if units == 0 {
        return Err("amount must be positive".into());
    }
    Ok(units)
}

pub struct SolanaTransfer {
    asset: String,
    amount: String,
    units: u64,
    recipient: [u8; 32],
    sender: [u8; 32],
    cluster: String,
    blockhash: [u8; 32],
    message: Vec<u8>,
    challenge: ChallengeRequest,
}
impl SolanaTransfer {
    pub fn challenge(&self) -> &ChallengeRequest {
        &self.challenge
    }
    pub fn new(
        asset: &str,
        amount: &str,
        to: &str,
        cluster: &str,
        sender: [u8; 32],
        blockhash: Option<&str>,
    ) -> Result<Self, String> {
        let decimals = match asset {
            "SOL" => 9,
            "USDC" => 6,
            _ => return Err("asset must be SOL or USDC".into()),
        };
        if !matches!(cluster, "devnet" | "testnet" | "mainnet-beta") {
            return Err("invalid Solana cluster".into());
        }
        if asset == "USDC" && cluster != "devnet" {
            return Err("the configured USDC mint is devnet-only".into());
        }
        let units = parse_amount(amount, decimals)?;
        let recipient = public_key(to)?;
        public_key(&bs58::encode(sender).into_string())?;
        if sender == recipient {
            return Err("self-transfer is not supported".into());
        }
        let blockhash = blockhash.map(decode32).transpose()?.unwrap_or([0; 32]);
        let tier = if cluster == "mainnet-beta"
            || units
                >= if asset == "SOL" {
                    100_000_000
                } else {
                    1_000_000
                } {
            RiskTier::T3
        } else {
            RiskTier::T2
        };
        let message = message(asset, sender, recipient, units, blockhash)?;
        let canonical = serde_json::json!([
            "SIGNET_SOLANA_TRANSFER_V1",
            asset,
            amount,
            units,
            to,
            cluster,
            bs58::encode(sender).into_string(),
            bs58::encode(blockhash).into_string(),
            hex::encode(&message)
        ])
        .to_string();
        let mut lines = vec![
            format!("SEND {asset} ({cluster})"),
            format!("AMOUNT {amount}"),
        ];
        // Keep every address character reviewable on the existing narrow OLED.
        for (label, value) in [
            ("TO", to.to_string()),
            ("FROM", bs58::encode(sender).into_string()),
            ("BLOCKHASH", bs58::encode(blockhash).into_string()),
        ] {
            for chunk in value.as_bytes().chunks(22) {
                lines.push(format!("{label} {}", String::from_utf8_lossy(chunk)));
            }
        }
        let req = challenge("solana", canonical.as_bytes(), tier, lines);
        Ok(Self {
            asset: asset.into(),
            amount: amount.into(),
            units,
            recipient,
            sender,
            cluster: cluster.into(),
            blockhash,
            message,
            challenge: req,
        })
    }
}

/// ATA = find_program_address([wallet, token_program, mint], associated_program).
/// Dalek's decompression rejects off-curve hashes, as required for Solana PDAs.
pub fn associated_token_address(wallet: [u8; 32], mint: [u8; 32]) -> Result<[u8; 32], String> {
    let token = decode32(TOKEN)?;
    let program = decode32(ASSOCIATED)?;
    for bump in (0..=255u8).rev() {
        let mut hash = Sha256::new();
        for seed in [
            &wallet[..],
            &token[..],
            &mint[..],
            &[bump],
            &program[..],
            b"ProgramDerivedAddress",
        ] {
            hash.update(seed);
        }
        let address: [u8; 32] = hash.finalize().into();
        if VerifyingKey::from_bytes(&address).is_err() {
            return Ok(address);
        }
    }
    Err("cannot derive associated token account".into())
}

fn message(
    asset: &str,
    sender: [u8; 32],
    recipient: [u8; 32],
    units: u64,
    blockhash: [u8; 32],
) -> Result<Vec<u8>, String> {
    // These fixed schemas have all compact-u16 lengths below 128, hence one byte each.
    let (keys, program, accounts, data, readonly) = if asset == "SOL" {
        let mut data = 2u32.to_le_bytes().to_vec(); // SystemInstruction::Transfer
        data.extend_from_slice(&units.to_le_bytes());
        (vec![sender, recipient, [0; 32]], 2u8, vec![0, 1], data, 1u8)
    } else {
        let mint = decode32(DEVNET_USDC)?;
        let mut data = vec![12]; // SPL TokenInstruction::TransferChecked
        data.extend_from_slice(&units.to_le_bytes());
        data.push(6);
        (
            vec![
                sender,
                associated_token_address(sender, mint)?,
                associated_token_address(recipient, mint)?,
                mint,
                decode32(TOKEN)?,
            ],
            4,
            vec![1, 3, 2, 0],
            data,
            2,
        )
    };
    let mut msg = vec![1, 0, readonly, keys.len() as u8];
    for key in keys {
        msg.extend_from_slice(&key);
    }
    msg.extend_from_slice(&blockhash);
    msg.extend_from_slice(&[1, program, accounts.len() as u8]);
    msg.extend_from_slice(&accounts);
    msg.push(data.len() as u8);
    msg.extend_from_slice(&data);
    Ok(msg)
}

#[derive(Debug, Serialize)]
pub struct SignedSolanaTransfer {
    pub transaction_base64: String,
    pub signature: String,
    pub sender: String,
    pub recipient: String,
    pub amount: String,
    pub amount_base_units: u64,
    pub asset: String,
    pub cluster: String,
    pub receipt: SignedReceipt,
}

pub fn execute_verified_solana_transfer(
    action: &SolanaTransfer,
    keypair: &Path,
    receipt: &SignedReceipt,
    pin: Option<&[u8]>,
    audit: &AuditLog,
) -> Result<SignedSolanaTransfer, String> {
    authorize_receipt(&action.challenge, receipt, pin, audit)?;
    // No keypair file access occurs until receipt verification and durable audit succeed.
    let file = open_host_file(keypair).map_err(|e| format!("open Solana keypair: {e}"))?;
    validate_keypair_mode(&file.metadata().map_err(|e| e.to_string())?)?;
    let mut raw = Vec::new();
    file.take(1025)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    if raw.len() > 1024 {
        return Err("oversized keypair".into());
    }
    let bytes: Vec<u8> =
        serde_json::from_slice(&raw).map_err(|e| format!("invalid Solana keypair JSON: {e}"))?;
    let bytes: [u8; 64] = bytes
        .try_into()
        .map_err(|_| "Solana keypair must be a 64-byte JSON array")?;
    let signer = SigningKey::from_keypair_bytes(&bytes)
        .map_err(|e| format!("invalid Solana keypair: {e}"))?;
    if signer.verifying_key().as_bytes() != &action.sender {
        return Err("keypair sender does not match approved sender".into());
    }
    let signature = signer.sign(&action.message);
    signer
        .verifying_key()
        .verify_strict(&action.message, &signature)
        .map_err(|e| format!("Ed25519 self verification: {e}"))?;
    let mut tx = vec![1];
    tx.extend_from_slice(&signature.to_bytes());
    tx.extend_from_slice(&action.message);
    Ok(SignedSolanaTransfer {
        transaction_base64: STANDARD.encode(tx),
        signature: bs58::encode(signature.to_bytes()).into_string(),
        sender: bs58::encode(action.sender).into_string(),
        recipient: bs58::encode(action.recipient).into_string(),
        amount: action.amount.clone(),
        amount_base_units: action.units,
        asset: action.asset.clone(),
        cluster: action.cluster.clone(),
        receipt: receipt.clone(),
    })
}
pub fn request_and_execute_solana_transfer(
    action: &SolanaTransfer,
    keypair: &Path,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<SignedSolanaTransfer, String> {
    let receipt = request_receipt(&action.challenge, transport, audit)?;
    execute_verified_solana_transfer(
        action,
        keypair,
        &receipt,
        transport.expected_pubkey(),
        audit,
    )
}

pub fn validate_devnet_broadcast(cluster: &str, blockhash: Option<&str>) -> Result<(), String> {
    let hash = blockhash.map(decode32).transpose()?;
    validate_broadcast_fields(cluster, hash.as_ref())
}

fn validate_broadcast_fields(cluster: &str, blockhash: Option<&[u8; 32]>) -> Result<(), String> {
    if cluster != "devnet" || blockhash.is_none_or(|hash| *hash == [0; 32]) {
        return Err("broadcast requires devnet and an explicit fresh --blockhash".into());
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct SolanaSubmission {
    #[serde(flatten)]
    pub signed: SignedSolanaTransfer,
    pub broadcast_status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub broadcast_response: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub broadcast_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirmation_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explorer_url: Option<String>,
}

impl SolanaSubmission {
    /// Emit recovery material before reporting an unsuccessful submission.
    pub fn write_json(&self, output: &mut impl std::io::Write) -> Result<(), String> {
        serde_json::to_writer(&mut *output, self).map_err(|e| e.to_string())?;
        output.write_all(b"\n").map_err(|e| e.to_string())?;
        output.flush().map_err(|e| e.to_string())?;
        if let Some(error) = &self.broadcast_error {
            return Err(format!(
                "signed transaction preserved; devnet submission failed: {error}"
            ));
        }
        Ok(())
    }
}

/// The submission callback allows offline recovery tests without any RPC access.
/// Invalid broadcast intent is rejected before approval or private-key access.
pub fn request_and_execute_solana_with_submission(
    action: &SolanaTransfer,
    keypair: &Path,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
    broadcast: bool,
    submit: impl FnOnce(&SolanaTransfer, &SignedSolanaTransfer) -> Result<serde_json::Value, String>,
) -> Result<SolanaSubmission, String> {
    if broadcast {
        validate_broadcast_fields(&action.cluster, Some(&action.blockhash))?;
    }
    let signed = request_and_execute_solana_transfer(action, keypair, transport, audit)?;
    let mut outcome = SolanaSubmission {
        signed,
        broadcast_status: "not_requested",
        broadcast_response: None,
        broadcast_error: None,
        confirmation_status: None,
        explorer_url: None,
    };
    if broadcast {
        match submit(action, &outcome.signed) {
            Ok(response) => {
                outcome.broadcast_status = "submitted";
                outcome.broadcast_response = Some(response);
            }
            Err(error) => {
                outcome.broadcast_status = "error";
                outcome.broadcast_error = Some(error);
            }
        }
    }
    Ok(outcome)
}

/// Explicit opt-in only; no RPC calls are made during transaction construction.
pub fn broadcast_devnet(
    action: &SolanaTransfer,
    signed: &SignedSolanaTransfer,
) -> Result<serde_json::Value, String> {
    broadcast_devnet_rpc(DEFAULT_SOLANA_RPC, action, signed)
}

pub fn broadcast_devnet_rpc(
    rpc_url: &str,
    action: &SolanaTransfer,
    signed: &SignedSolanaTransfer,
) -> Result<Value, String> {
    validate_broadcast_fields(&action.cluster, Some(&action.blockhash))?;
    let result = rpc_result(
        rpc_url,
        "sendTransaction",
        json!([signed.transaction_base64, {"encoding":"base64","skipPreflight":false,"preflightCommitment":"confirmed"}]),
        DEFAULT_RPC_TIMEOUT,
    )?;
    if result.as_str() != Some(&signed.signature) {
        return Err("Solana RPC returned a signature different from the signed transaction".into());
    }
    Ok(json!({"jsonrpc":"2.0","id":1,"result":result}))
}

pub fn fetch_latest_blockhash(rpc_url: &str) -> Result<String, String> {
    let result = rpc_result(
        rpc_url,
        "getLatestBlockhash",
        json!([{"commitment":"confirmed"}]),
        DEFAULT_RPC_TIMEOUT,
    )?;
    let blockhash = result["value"]["blockhash"]
        .as_str()
        .ok_or("missing Solana RPC blockhash")?;
    validate_devnet_broadcast("devnet", Some(blockhash))?;
    Ok(blockhash.into())
}

pub(crate) fn prepare_live_blockhash(
    rpc_url: &str,
    cluster: &str,
    blockhash: Option<&str>,
) -> Result<String, String> {
    if cluster != "devnet" {
        return Err("live Solana transfers require devnet".into());
    }
    if let Some(value) = blockhash {
        validate_devnet_broadcast(cluster, Some(value))?;
    }
    // The Legacy message itself carries no cluster ID.
    let genesis = rpc_result(rpc_url, "getGenesisHash", json!([]), DEFAULT_RPC_TIMEOUT)?;
    if genesis.as_str() != Some(DEVNET_GENESIS_HASH) {
        return Err("configured Solana RPC is not devnet".into());
    }
    match blockhash {
        Some(value) => Ok(value.into()),
        None => fetch_latest_blockhash(rpc_url),
    }
}

fn rpc_result(
    rpc_url: &str,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string();
    let response = https_request_with_timeout(
        "POST",
        rpc_url,
        &[("Content-Type", "application/json")],
        Some(body.as_bytes()),
        timeout,
    )
    .map_err(|e| format!("Solana {method}: {e}"))?;
    if response.status != 200 {
        return Err(format!("Solana {method} failed (HTTP {})", response.status));
    }
    let mut value: Value = serde_json::from_slice(&response.body)
        .map_err(|_| format!("invalid Solana {method} response"))?;
    if let Some(error) = value.get("error").filter(|error| !error.is_null()) {
        // The provider can echo credentials in message/data. Only surface the numeric code.
        return Err(match error["code"].as_i64() {
            Some(code) => format!("Solana {method} RPC error {code}"),
            None => format!("Solana {method} RPC error"),
        });
    }
    if value["jsonrpc"] != "2.0" || value["id"] != 1 {
        return Err(format!("unexpected Solana {method} response"));
    }
    value
        .as_object_mut()
        .and_then(|value| value.remove("result"))
        .ok_or_else(|| format!("missing Solana {method} result"))
}

pub fn poll_signature_confirmation(
    rpc_url: &str,
    signature: &str,
    max_wait_secs: u64,
) -> Result<String, String> {
    if signature.len() > 88
        || !bs58::decode(signature)
            .into_vec()
            .is_ok_and(|bytes| bytes.len() == 64)
    {
        return Err("invalid Solana transaction signature".into());
    }
    let started = Instant::now();
    let max_wait = Duration::from_secs(max_wait_secs);
    loop {
        let remaining = max_wait.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err("timed out waiting for Solana confirmation".into());
        }
        let result = rpc_result(
            rpc_url,
            "getSignatureStatuses",
            json!([[signature], {"searchTransactionHistory":true}]),
            DEFAULT_RPC_TIMEOUT.min(remaining),
        )?;
        let status = result["value"]
            .get(0)
            .ok_or("missing Solana signature status")?;
        if !status.is_null() {
            if !status
                .get("err")
                .ok_or("missing Solana transaction execution status")?
                .is_null()
            {
                return Err("Solana transaction execution failed".into());
            }
            if let Some(confirmation @ ("confirmed" | "finalized")) =
                status["confirmationStatus"].as_str()
            {
                return Ok(confirmation.into());
            }
        }
        std::thread::sleep(
            Duration::from_millis(1500).min(max_wait.saturating_sub(started.elapsed())),
        );
    }
}

pub(crate) fn request_and_execute_live_solana(
    action: &SolanaTransfer,
    keypair: &Path,
    rpc_url: &str,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<SolanaSubmission, String> {
    let mut outcome = request_and_execute_solana_with_submission(
        action,
        keypair,
        transport,
        audit,
        true,
        |action, signed| broadcast_devnet_rpc(rpc_url, action, signed),
    )?;
    outcome.explorer_url = Some(format!(
        "https://explorer.solana.com/tx/{}?cluster=devnet",
        outcome.signed.signature
    ));
    if outcome.broadcast_status == "submitted" {
        match poll_signature_confirmation(
            rpc_url,
            &outcome.signed.signature,
            CONFIRMATION_WAIT_SECS,
        ) {
            Ok(status) => outcome.confirmation_status = Some(status),
            Err(error) => outcome.broadcast_error = Some(error),
        }
    }
    Ok(outcome)
}
