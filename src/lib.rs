use alloy_primitives::{Address, U256};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use sov_state::{
    nomt::{zk_storage::NomtVerifierStorage, NomtMultiProof},
    DefaultStorageSpec, SlotKey, SlotValue, StateRoot, Storage, StorageProof, StorageRoot,
};
use thiserror::Error;

type Nomt = NomtVerifierStorage<DefaultStorageSpec<Sha256>>;

/// The magic value that indicates this an EVM module storage entry (11) and comes from the account_storage statemap (2)
const EXPECTED_PREFIX: &[u8; 2] = &[11, 2];

/// Errors that can occur when verifying a storage proof.
#[derive(Debug, Error)]
pub enum ProofVerificationError {
    #[error("slot key too short. This means that the returned proof is not a valid storage slot proof!")]
    SlotKeyTooShort,
    #[error("wrong slot key prefix: got {got:?}, expected {expected:?}. This means that the returned proof is not a valid storage slot proof!")]
    WrongSlotKeyPrefix { got: [u8; 2], expected: [u8; 2] },
    #[error("failed to deserialize storage slot key: {0}. This means that the returned proof is not a valid storage slot proof!")]
    SlotKeyDecode(String),
    #[error("contract address in proof does not match: got {got}, expected {expected}")]
    AddressMismatch { got: Address, expected: Address },
    #[error("index in proof does not match: got {got}, expected {expected}")]
    IndexMismatch { got: U256, expected: U256 },
    #[error("the returned merkle proof is invalid: {0}")]
    InvalidProof(String),
    #[error("failed to deserialize storage slot value: {0}. This means that the returned proof is not a valid storage slot proof!")]
    ValueDecode(String),
}

/// The response from the `ext_getStorageProof` RPC endpoint.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GetProofResponse {
    /// The key, value, and merkle proof
    pub proof: StorageProof<NomtMultiProof>,
    /// The state root that the proof was generated against. Clients who do not trust their RPC
    /// should separately verify that the state root matches the state root in the included EVM block.
    pub state_root: StorageRoot<DefaultStorageSpec<Sha256>>,
    /// The block number of the EVM block which contains state root. Consumers of the proof can fetch that block
    /// and verify that the state root matches the one in the proof.
    /// 
    /// Note that the EVM block with this number may not be available for a few seconds, since EVM blocks contain a slightly stale state root.
    /// If it's not available, simply retry in a few seconds.
    /// 
    /// ```rust,no_run
    /// let state_root = eth_get_block_by_number(response.state_root_block_number).await?.result.state_root;
    /// let expected_state_root = response.evm_state_root();
    /// assert_eq!(state_root, expected_state_root);
    /// ```
    pub state_root_block_number: u64,
}

impl GetProofResponse {
    /// Returns the state root in a format that can be compared to the state root of an EVM block.
    pub fn evm_state_root(&self) -> [u8; 32] {
        self.state_root.namespace_root(sov_state::ProvableNamespace::User)
    }
}

/// Verifies the storage proof and returns the decoded value.
pub fn verify_storage_proof(
    address: Address,
    index: U256,
    response: GetProofResponse,
) -> Result<U256, ProofVerificationError> {
    let GetProofResponse {
        proof, state_root, ..
    } = response;

    // Verify that the merkle proof is valid
    let (key, value) = Nomt::open_proof(state_root, proof)
        .map_err(|err| ProofVerificationError::InvalidProof(err.to_string()))?;
    // Check that the merkle location corresponds to requested storage slot
    verify_account_storage_slot_key(&key, address, index)?;
    // Decode and return the value
    decode_storage_value(value.as_ref())
}

/// Verifies that the given key is the actual storage slot key for the given address and index.
fn verify_account_storage_slot_key(
    key: &SlotKey,
    address: Address,
    index: U256,
) -> Result<(), ProofVerificationError> {
    let bytes = key.as_ref();

    // Check that the key has the expected prefix
    {
        if bytes.len() < 2 {
            return Err(ProofVerificationError::SlotKeyTooShort);
        }
    
        if &bytes[..2] != EXPECTED_PREFIX {
            return Err(ProofVerificationError::WrongSlotKeyPrefix {
                got: [bytes[0], bytes[1]],
                expected: *EXPECTED_PREFIX,
            });
        }
    }
   
    // Deserialize the address and index from the key
    let (got_address, got_index): (Address, U256) =
        bcs::from_bytes(&bytes[2..]).map_err(|err| {
            ProofVerificationError::SlotKeyDecode(err.to_string())
        })?;

    // Check that the address in the key matches the requested address
    if got_address != address {
        return Err(ProofVerificationError::AddressMismatch {
            got: got_address,
            expected: address,
        });
    }

    // Check that the index in the key matches the requested index
    if got_index != index {
        return Err(ProofVerificationError::IndexMismatch {
            got: got_index,
            expected: index,
        });
    }

    Ok(())
}

fn decode_storage_value(value: Option<&SlotValue>) -> Result<U256, ProofVerificationError> {
    match value {
        Some(value) => bcs::from_bytes(value.as_ref())
            .map_err(|err| ProofVerificationError::ValueDecode(err.to_string())),
        None => Ok(U256::ZERO), // The EVM defines empty storage slots to contain 0
    }
}
