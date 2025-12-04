use alloy_sol_types::SolType;
use axum::{routing::get, routing::post, Json, Router};
use cylend_lib::{
    Asset, LendingNote, OpType, Prices, PublicValuesStruct, ReserveConfig, MERKLE_DEPTH,
};
use serde::{Deserialize, Serialize};
use sp1_sdk::{include_elf, network::NetworkMode, Prover, ProverClient, SP1Stdin};
use thiserror::Error;
use tokio::net::TcpListener;
use tracing::{error, info};

/// ELF program yang sama dengan yang digunakan oleh crate `script`.
const CYLEND_ELF: &[u8] = include_elf!("cylend-program");

#[derive(Debug, Error)]
enum BackendError {
    #[error("internal error")]
    Internal,
}

impl axum::response::IntoResponse for BackendError {
    fn into_response(self) -> axum::response::Response {
        let body = axum::Json(serde_json::json!({
            "error": self.to_string()
        }));
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, body).into_response()
    }
}

#[derive(Debug, Deserialize)]
struct GenerateProofRequest {
    /// Jenis operasi: 0=Deposit, 1=Borrow, 2=Repay, 3=Liquidate.
    op: u8,
    /// Aset: 0=MNT, 1=WMNT, 2=USDC.
    asset: u8,
    /// Jumlah aset (satuan on-chain), dikirim sebagai string decimal agar
    /// tidak kehilangan presisi di sisi JavaScript.
    amount: String,
}

#[derive(Debug, Serialize)]
struct GenerateProofResponse {
    /// Public values ABI-encoded (siap dikirim ke kontrak).
    public_values: String,
    /// Proof bytes (Groth16) dalam hex string `0x...`.
    proof: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let app = Router::new()
        .route("/health", get(health))
        .route("/generate-proof", post(generate_proof));

    let listener = TcpListener::bind("0.0.0.0:8080").await?;
    info!("Starting backend on 0.0.0.0:8080");
    axum::serve(listener, app).await?;

    Ok(())
}

async fn health() -> &'static str {
    "ok"
}

async fn generate_proof(
    Json(req): Json<GenerateProofRequest>,
) -> Result<Json<GenerateProofResponse>, BackendError> {
    // Konversi op & asset.
    let op = match req.op {
        0 => OpType::Deposit,
        1 => OpType::Borrow,
        2 => OpType::Repay,
        3 => OpType::Liquidate,
        _ => return Err(BackendError::Internal),
    };
    let _asset = Asset::from_u8(req.asset).ok_or(BackendError::Internal)?;

    // Parse amount dari string decimal ke u128.
    let amount: u128 = req.amount.parse().map_err(|e| {
        error!("failed to parse amount '{}': {:?}", req.amount, e);
        BackendError::Internal
    })?;

    // TODO: Di versi production, note, prices, config, dan Merkle siblings
    // harus dibaca dari storage + chain. Untuk saat ini kita pakai nilai demo
    // yang sama dengan script lokal.

    let prices = Prices {
        mnt_price_e18: 1_000_000_000_000_000_000,
        wmnt_price_e18: 1_000_000_000_000_000_000,
        usdc_price_e18: 1_000_000_000_000_000_000,
    };
    let cfg = ReserveConfig {
        ltv_bps: 7_000,
        liquidation_threshold_bps: 8_000,
    };

    let note = LendingNote {
        owner_id: [1u8; 32],
        collateral_mnt: 10_000_000_000_000_000_000,
        collateral_wmnt: 0,
        collateral_usdc: 0,
        debt_mnt: 0,
        debt_wmnt: 0,
        debt_usdc: 0,
        nonce: 42,
    };

    // Leaf index & Merkle siblings demo.
    let leaf_index: u32 = 0;
    let zero: [u8; 32] = [0u8; 32];

    let mut stdin = SP1Stdin::new();
    stdin.write(&leaf_index);
    stdin.write(&req.op);
    stdin.write(&req.asset);
    stdin.write(&amount);
    stdin.write(&prices.mnt_price_e18);
    stdin.write(&prices.wmnt_price_e18);
    stdin.write(&prices.usdc_price_e18);
    // cfg MNT
    stdin.write(&cfg.ltv_bps);
    stdin.write(&cfg.liquidation_threshold_bps);
    // cfg WMNT
    stdin.write(&cfg.ltv_bps);
    stdin.write(&cfg.liquidation_threshold_bps);
    // cfg USDC
    stdin.write(&cfg.ltv_bps);
    stdin.write(&cfg.liquidation_threshold_bps);

    // Note lama
    stdin.write(&note.owner_id);
    stdin.write(&note.collateral_mnt);
    stdin.write(&note.collateral_wmnt);
    stdin.write(&note.collateral_usdc);
    stdin.write(&note.debt_mnt);
    stdin.write(&note.debt_wmnt);
    stdin.write(&note.debt_usdc);
    stdin.write(&note.nonce);

    // Siblings Merkle (nol semua).
    for _ in 0..MERKLE_DEPTH {
        stdin.write(&zero);
    }

    // Jika liquidasi, tambahkan collateral_asset (demo = MNT).
    if matches!(op, OpType::Liquidate) {
        let collateral_asset: u8 = Asset::Mnt as u8;
        stdin.write(&collateral_asset);
    }

    // Setup & prove lewat Prover Network mainnet.
    let client = ProverClient::builder()
        .network_for(NetworkMode::Mainnet)
        .build();
    let (pk, _vk) = client.setup(CYLEND_ELF);
    let proof = client.prove(&pk, &stdin).groth16().run().map_err(|e| {
        error!("prove error: {:?}", e);
        BackendError::Internal
    })?;

    let bytes = proof.public_values.as_slice();
    let pv = PublicValuesStruct::abi_decode(bytes).map_err(|e| {
        error!("abi_decode error: {:?}", e);
        BackendError::Internal
    })?;

    info!(
        "Generated proof: oldRoot={:?}, newRoot={:?}, opType={}",
        pv.oldRoot, pv.newRoot, pv.opType
    );

    let public_values_hex = format!("0x{}", hex::encode(bytes));
    let proof_hex = format!("0x{}", hex::encode(proof.bytes()));

    Ok(Json(GenerateProofResponse {
        public_values: public_values_hex,
        proof: proof_hex,
    }))
}
