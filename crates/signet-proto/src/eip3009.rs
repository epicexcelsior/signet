use sha3::{Digest, Keccak256};

use crate::types::Eip3009Intent;

/// `keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)")`
pub const EIP712_DOMAIN_TYPEHASH: [u8; 32] = [
    0x8b, 0x73, 0xc3, 0xc6, 0x9b, 0xb8, 0xfe, 0x3d, 0x51, 0x2e, 0xcc, 0x4c, 0xf7, 0x59, 0xcc, 0x79,
    0x23, 0x9f, 0x7b, 0x17, 0x9b, 0x0f, 0xfa, 0xca, 0xa9, 0xa7, 0x5d, 0x52, 0x2b, 0x39, 0x40, 0x0f,
];

/// `keccak256("TransferWithAuthorization(address from,address to,uint256 value,uint256 validAfter,uint256 validBefore,bytes32 nonce)")`
pub const TRANSFER_WITH_AUTHORIZATION_TYPEHASH: [u8; 32] = [
    0x7c, 0x7c, 0x6c, 0xdb, 0x67, 0xa1, 0x87, 0x43, 0xf4, 0x9e, 0xc6, 0xfa, 0x9b, 0x35, 0xf5, 0x0d,
    0x52, 0xed, 0x05, 0xcb, 0xed, 0x4c, 0xc5, 0x92, 0xe1, 0x3b, 0x44, 0x50, 0x1c, 0x1a, 0x22, 0x67,
];

pub fn keccak256(data: &[u8]) -> [u8; 32] {
    let mut hasher = Keccak256::new();
    hasher.update(data);
    let out = hasher.finalize();
    let mut res = [0u8; 32];
    res.copy_from_slice(&out);
    res
}

#[inline]
fn abi_encode_u64(val: u64) -> [u8; 32] {
    let mut buf = [0u8; 32];
    buf[24..32].copy_from_slice(&val.to_be_bytes());
    buf
}

#[inline]
fn abi_encode_address(addr: &[u8; 20]) -> [u8; 32] {
    let mut buf = [0u8; 32];
    buf[12..32].copy_from_slice(addr);
    buf
}

/// Computes the EIP-712 domain separator on-device from raw intent fields.
pub fn domain_separator(intent: &Eip3009Intent) -> [u8; 32] {
    let name_hash = keccak256(intent.token_name.as_bytes());
    let version_hash = keccak256(intent.token_version.as_bytes());
    let mut hasher = Keccak256::new();
    hasher.update(EIP712_DOMAIN_TYPEHASH);
    hasher.update(name_hash);
    hasher.update(version_hash);
    hasher.update(abi_encode_u64(intent.chain_id));
    hasher.update(abi_encode_address(&intent.verifying_contract));
    let out = hasher.finalize();
    let mut res = [0u8; 32];
    res.copy_from_slice(&out);
    res
}

/// Computes the EIP-3009 `TransferWithAuthorization` struct hash on-device.
pub fn struct_hash(intent: &Eip3009Intent) -> [u8; 32] {
    let mut hasher = Keccak256::new();
    hasher.update(TRANSFER_WITH_AUTHORIZATION_TYPEHASH);
    hasher.update(abi_encode_address(&intent.from));
    hasher.update(abi_encode_address(&intent.to));
    hasher.update(abi_encode_u64(intent.value_micro_usdc));
    hasher.update(abi_encode_u64(intent.valid_after));
    hasher.update(abi_encode_u64(intent.valid_before));
    hasher.update(intent.nonce);
    let out = hasher.finalize();
    let mut res = [0u8; 32];
    res.copy_from_slice(&out);
    res
}

/// Computes the final EIP-712 signing digest `keccak256(0x19 || 0x01 || domainSeparator || structHash)`.
pub fn signing_digest(intent: &Eip3009Intent) -> [u8; 32] {
    let ds = domain_separator(intent);
    let sh = struct_hash(intent);
    let mut hasher = Keccak256::new();
    hasher.update([0x19, 0x01]);
    hasher.update(ds);
    hasher.update(sh);
    let out = hasher.finalize();
    let mut res = [0u8; 32];
    res.copy_from_slice(&out);
    res
}
