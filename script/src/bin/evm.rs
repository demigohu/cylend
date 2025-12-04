//! An end-to-end example of using the SP1 SDK to generate a proof of a program that can have an
//! EVM-Compatible proof generated which can be verified on-chain.
//!
//! You can run this script using the following command:
//! ```shell
//! RUST_LOG=info cargo run --release --bin evm -- --system groth16
//! ```
//! or
//! ```shell
//! RUST_LOG=info cargo run --release --bin evm -- --system plonk
//! ```

use alloy_sol_types::SolType;
use clap::{Parser, ValueEnum};
use cylend_lib::{
    Asset, LendingNote, OpType, Prices, PublicValuesStruct, ReserveConfig, MERKLE_DEPTH,
};
use serde::{Deserialize, Serialize};
use sp1_sdk::{
    include_elf, network::NetworkMode, HashableKey, Prover, ProverClient, SP1ProofWithPublicValues,
    SP1Stdin, SP1VerifyingKey,
};
use std::path::PathBuf;

/// The ELF (executable and linkable format) file for the Succinct RISC-V zkVM.
pub const CYLEND_ELF: &[u8] = include_elf!("cylend-program");

/// The arguments for the EVM command.
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct EVMArgs {
    /// Pilih jenis operasi: 0=Deposit, 1=Borrow, 2=Repay, 3=Liquidate.
    #[arg(long, default_value = "0")]
    op: u8,

    /// Pilih aset: 0=MNT, 1=WMNT, 2=USDC (untuk liquidation ini adalah debt asset).
    #[arg(long, default_value = "0")]
    asset: u8,

    /// Jumlah aset (dalam satuan on-chain, mis. 1e18 untuk MNT/WMNT, 1e6 untuk USDC).
    #[arg(long, default_value = "1000000000000000000")] // 1e18 default
    amount: u128,
    #[arg(long, value_enum, default_value = "groth16")]
    system: ProofSystem,
}

/// Enum representing the available proof systems
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum, Debug)]
enum ProofSystem {
    Plonk,
    Groth16,
}

/// A fixture that can be used to test the verification of SP1 zkVM proofs inside Solidity.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SP1CylendProofFixture {
    old_root: String,
    new_root: String,
    note_commitment_new: String,
    nullifier_old: String,
    vkey: String,
    public_values: String,
    proof: String,
}

fn build_demo_stdin(args: &EVMArgs) -> SP1Stdin {
    let mut stdin = SP1Stdin::new();

    // 1. Posisi leaf di Merkle tree.
    let leaf_index: u32 = 0;
    stdin.write(&leaf_index);

    // 2. OpType, asset, amount.
    stdin.write(&args.op);
    stdin.write(&args.asset);
    stdin.write(&args.amount);

    // 3. Harga aset (semua 1e18 untuk demo).
    let prices = Prices {
        mnt_price_e18: 1_000_000_000_000_000_000,
        wmnt_price_e18: 1_000_000_000_000_000_000,
        usdc_price_e18: 1_000_000_000_000_000_000,
    };
    stdin.write(&prices.mnt_price_e18);
    stdin.write(&prices.wmnt_price_e18);
    stdin.write(&prices.usdc_price_e18);

    // 4. Konfigurasi risiko sederhana (LTV / liquidation threshold sama).
    let cfg = ReserveConfig {
        ltv_bps: 7_000,                   // 70%
        liquidation_threshold_bps: 8_000, // 80%
    };
    // MNT
    stdin.write(&cfg.ltv_bps);
    stdin.write(&cfg.liquidation_threshold_bps);
    // WMNT
    stdin.write(&cfg.ltv_bps);
    stdin.write(&cfg.liquidation_threshold_bps);
    // USDC
    stdin.write(&cfg.ltv_bps);
    stdin.write(&cfg.liquidation_threshold_bps);

    // 5. Note awal (posisi user).
    let note = LendingNote {
        owner_id: [1u8; 32],
        collateral_mnt: 10_000_000_000_000_000_000, // 10 MNT
        collateral_wmnt: 0,
        collateral_usdc: 0,
        debt_mnt: 0,
        debt_wmnt: 0,
        debt_usdc: 0,
        nonce: 42,
    };
    stdin.write(&note.owner_id);
    stdin.write(&note.collateral_mnt);
    stdin.write(&note.collateral_wmnt);
    stdin.write(&note.collateral_usdc);
    stdin.write(&note.debt_mnt);
    stdin.write(&note.debt_wmnt);
    stdin.write(&note.debt_usdc);
    stdin.write(&note.nonce);

    // 6. Merkle siblings (semua nol untuk demo).
    let zero: [u8; 32] = [0u8; 32];
    for _ in 0..MERKLE_DEPTH {
        stdin.write(&zero);
    }

    // 7. Jika operasi adalah Liquidate, tambahkan collateral_asset.
    if args.op == OpType::Liquidate as u8 {
        let collateral_asset: u8 = Asset::Mnt as u8;
        stdin.write(&collateral_asset);
    }

    stdin
}

fn main() {
    // Setup the logger.
    sp1_sdk::utils::setup_logger();

    // Parse the command line arguments.
    let args = EVMArgs::parse();

    // Setup the prover client untuk Prover Network mainnet.
    let client = ProverClient::builder()
        .network_for(NetworkMode::Mainnet)
        .build();

    // Setup the program.
    let (pk, vk) = client.setup(CYLEND_ELF);

    // Setup the inputs untuk satu aksi lending demo.
    let stdin = build_demo_stdin(&args);
    println!(
        "Proof System: {:?}, op: {}, asset: {}, amount: {}",
        args.system, args.op, args.asset, args.amount
    );

    // Generate the proof based on the selected proof system.
    let proof = match args.system {
        ProofSystem::Plonk => client.prove(&pk, &stdin).plonk().run(),
        ProofSystem::Groth16 => client.prove(&pk, &stdin).groth16().run(),
    }
    .expect("failed to generate proof");

    create_proof_fixture(&proof, &vk, args.system);
}

/// Create a fixture for the given proof.
fn create_proof_fixture(
    proof: &SP1ProofWithPublicValues,
    vk: &SP1VerifyingKey,
    system: ProofSystem,
) {
    // Deserialize the public values.
    let bytes = proof.public_values.as_slice();
    let decoded = PublicValuesStruct::abi_decode(bytes).unwrap();

    // Create the testing fixture so we can test things end-to-end.
    let fixture = SP1CylendProofFixture {
        old_root: format!("{:?}", decoded.oldRoot),
        new_root: format!("{:?}", decoded.newRoot),
        note_commitment_new: format!("{:?}", decoded.noteCommitmentNew),
        nullifier_old: format!("{:?}", decoded.nullifierOld),
        vkey: vk.bytes32().to_string(),
        public_values: format!("0x{}", hex::encode(bytes)),
        proof: format!("0x{}", hex::encode(proof.bytes())),
    };

    // The verification key is used to verify that the proof corresponds to the execution of the
    // program on the given input.
    //
    // Note that the verification key stays the same regardless of the input.
    println!("Verification Key: {}", fixture.vkey);

    // The public values are the values which are publicly committed to by the zkVM.
    //
    // If you need to expose the inputs or outputs of your program, you should commit them in
    // the public values.
    println!("Public Values: {}", fixture.public_values);

    // The proof proves to the verifier that the program was executed with some inputs that led to
    // the give public values.
    println!("Proof Bytes: {}", fixture.proof);

    // Save the fixture to a file.
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../contracts/src/fixtures");
    std::fs::create_dir_all(&fixture_path).expect("failed to create fixture path");
    std::fs::write(
        fixture_path.join(format!("{:?}-fixture.json", system).to_lowercase()),
        serde_json::to_string_pretty(&fixture).unwrap(),
    )
    .expect("failed to write fixture");
}
