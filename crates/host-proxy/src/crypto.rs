use k256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use k256::ecdsa::{RecoveryId, Signature, SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use signet_proto::{canonical_receipt_digest, SignedReceipt, PROTOCOL_VERSION};

#[derive(Debug, Clone)]
pub struct LocalSigner {
    signing_key: SigningKey,
}

impl LocalSigner {
    pub fn generate() -> Self {
        Self {
            signing_key: SigningKey::random(&mut OsRng),
        }
    }

    pub fn from_bytes(secret: &[u8; 32]) -> Result<Self, String> {
        let signing_key =
            SigningKey::from_slice(secret).map_err(|e| format!("invalid signing key: {e}"))?;
        Ok(Self { signing_key })
    }

    pub fn pubkey_compressed(&self) -> Vec<u8> {
        self.signing_key
            .verifying_key()
            .to_encoded_point(true)
            .as_bytes()
            .to_vec()
    }

    pub fn sign_prehash(&self, digest: &[u8; 32]) -> Result<Vec<u8>, String> {
        let sig: Signature = self
            .signing_key
            .sign_prehash(digest)
            .map_err(|e| format!("ecdsa sign failed: {e}"))?;
        Ok(sig.to_bytes().to_vec())
    }

    pub fn sign_eip3009_recoverable(&self, digest: &[u8; 32]) -> Result<Vec<u8>, String> {
        let (signature, recovery_id) = self
            .signing_key
            .sign_prehash_recoverable(digest)
            .map_err(|e| format!("EIP-3009 signing failed: {e}"))?;
        if recovery_id.is_x_reduced() {
            return Err("EIP-3009 recovery ID cannot be encoded as EVM v".into());
        }
        let mut bytes = signature.to_bytes().to_vec();
        bytes.push(27 + recovery_id.to_byte());
        Ok(bytes)
    }
}

pub fn verify_eip3009_signature(
    digest: &[u8; 32],
    sig65: &[u8],
    expected_pubkey: &[u8],
) -> Result<(), String> {
    let bytes: &[u8; 65] = sig65
        .try_into()
        .map_err(|_| "EIP-3009 signature must be 65 bytes")?;
    let recovery_id = match bytes[64] {
        27 => RecoveryId::new(false, false),
        28 => RecoveryId::new(true, false),
        _ => return Err("invalid EIP-3009 recovery byte".into()),
    };
    let signature = Signature::from_slice(&bytes[..64])
        .map_err(|e| format!("invalid EIP-3009 signature: {e}"))?;
    let recovered = VerifyingKey::recover_from_prehash(digest, &signature, recovery_id)
        .map_err(|e| format!("EIP-3009 key recovery failed: {e}"))?;
    let expected = VerifyingKey::from_sec1_bytes(expected_pubkey)
        .map_err(|e| format!("invalid EIP-3009 public key: {e}"))?;
    if recovered != expected {
        return Err("EIP-3009 signature does not match the signer public key".into());
    }
    Ok(())
}

/// Verifies a receipt and checks its signer against the configured pin, when supplied.
pub fn verify_receipt(
    receipt: &SignedReceipt,
    expected_pubkey: Option<&[u8]>,
) -> Result<(), String> {
    if receipt.v != PROTOCOL_VERSION {
        return Err(format!(
            "unsupported receipt protocol version {}",
            receipt.v
        ));
    }
    if expected_pubkey.is_some_and(|key| receipt.signer_pubkey.as_slice() != key) {
        return Err("receipt signer does not match the pinned public key".into());
    }
    if receipt.decision == signet_proto::Decision::KillSwitch && receipt.signature.is_empty() {
        return Err("Blocked by STOP (unsigned KILL_SWITCH). No signed approval issued.".into());
    }
    let vk = VerifyingKey::from_sec1_bytes(&receipt.signer_pubkey)
        .map_err(|e| format!("invalid signer_pubkey SEC1 bytes: {e}"))?;
    let sig = Signature::from_slice(&receipt.signature)
        .map_err(|e| format!("invalid signature bytes: {e}"))?;
    let digest = canonical_receipt_digest(
        receipt.v,
        &receipt.challenge_id,
        receipt.effective_tier,
        receipt.decision,
        receipt.request_voice_steer,
        receipt.voice_steer_note.as_deref(),
        &receipt.signed_digest,
        receipt.eip3009_signature.as_deref(),
        receipt.policy_epoch,
        receipt.cumulative_spent_micro_usdc,
        receipt.device_ts_ms,
    );
    vk.verify_prehash(&digest, &sig)
        .map_err(|e| format!("signature verification failed: {e}"))?;
    if let Some(signature) = &receipt.eip3009_signature {
        verify_eip3009_signature(&receipt.signed_digest, signature, &receipt.signer_pubkey)?;
    }
    Ok(())
}
