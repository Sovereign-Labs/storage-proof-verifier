use std::error::Error;

use alloy_primitives::{Address, U256};
use clap::Parser;
use sov_storage_proof_verifier::{verify_storage_proof, GetProofResponse};
use jsonrpsee::{
    core::client::ClientT,
    http_client::HttpClientBuilder,
    rpc_params,
};

type BoxError = Box<dyn Error + Send + Sync>;

#[derive(Parser, Debug)]
struct Args {
    #[arg(short, long, default_value = "http://localhost:12346/rpc")]
    rpc_url: String,

    #[arg(short, long, default_value = "0")]
    slot: U256,

    #[arg(
        short,
        long,
        default_value = "0x1234567890123456789012345678901234567890"
    )]
    contract_address: Address,
}

async fn fetch_proof(
    rpc_url: &str,
    contract_address: Address,
    index: U256,
) -> Result<GetProofResponse, BoxError> {
    let client = HttpClientBuilder::default().build(rpc_url)?;
    client
        .request("ext_getStorageProof", rpc_params![contract_address, index])
        .await
        .map_err(Into::into)
}

#[tokio::main]
async fn main() -> Result<(), BoxError> {
    let args = Args::parse();
    let proof = fetch_proof(&args.rpc_url, args.contract_address, args.slot).await?;
    let value = verify_storage_proof(args.contract_address, args.slot, proof)?;
    println!("verified value: {value}");
    Ok(())
}
