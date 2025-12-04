//! An end-to-end example of using the SP1 SDK to generate a proof of a program that can be executed
//! or have a core proof generated.
//!
//! You can run this script using the following command:
//! ```shell
//! RUST_LOG=info cargo run --release -- --execute
//! ```
//! or
//! ```shell
//! RUST_LOG=info cargo run --release -- --prove
//! ```

use alloy_sol_types::SolType;
use clap::Parser;
use cylend_lib::{
    Asset, LendingNote, OpType, Prices, PublicValuesStruct, ReserveConfig, MERKLE_DEPTH,
};
use sp1_sdk::{include_elf, network::NetworkMode, Prover, ProverClient, SP1Stdin};

/// The ELF (executable and linkable format) file for the Succinct RISC-V zkVM.
pub const CYLEND_ELF: &[u8] = include_elf!("cylend-program");

/// The arguments for the command.
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    #[arg(long)]
    execute: bool,

    #[arg(long)]
    prove: bool,

    /// Pilih jenis operasi: 0=Deposit, 1=Borrow, 2=Repay, 3=Liquidate.
    #[arg(long, default_value = "0")]
    op: u8,

    /// Pilih aset: 0=MNT, 1=WMNT, 2=USDC (untuk liquidation ini adalah debt asset).
    #[arg(long, default_value = "0")]
    asset: u8,

    /// Jumlah aset (dalam satuan on-chain, mis. 1e18 untuk MNT/WMNT, 1e6 untuk USDC).
    #[arg(long, default_value = "1000000000000000000")] // 1e18 default
    amount: u128,
}

fn build_demo_stdin(args: &Args) -> SP1Stdin {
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
    //
    // Untuk demo: user punya collateral 10 MNT, 0 WMNT, 0 USDC dan tidak punya debt.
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
        // Misal collateral asset = MNT (0).
        let collateral_asset: u8 = Asset::Mnt as u8;
        stdin.write(&collateral_asset);
    }

    stdin
}

fn main() {
    // Setup the logger.
    sp1_sdk::utils::setup_logger();
    dotenv::dotenv().ok();

    // Parse the command line arguments.
    let args = Args::parse();

    if args.execute == args.prove {
        eprintln!("Error: You must specify either --execute or --prove");
        std::process::exit(1);
    }

    // Setup the prover client untuk Prover Network mainnet.
    let client = ProverClient::builder()
        .network_for(NetworkMode::Mainnet)
        .build();
    let stdin = build_demo_stdin(&args);

    if args.execute {
        // Execute the program
        // Untuk saat ini kita tidak memberikan stdin nyata; program akan
        // membaca input dari prover-side. Ini hanya contoh eksekusi.
        let (output, report) = client.execute(CYLEND_ELF, &stdin).run().unwrap();
        println!("Program executed successfully.");

        // Decode public values hanya untuk memastikan ABI decoding bekerja.
        let _decoded = PublicValuesStruct::abi_decode(output.as_slice()).unwrap();
        println!("Decoded PublicValuesStruct from program output.");

        // Record the number of cycles executed.
        println!("Number of cycles: {}", report.total_instruction_count());
    } else {
        // Setup the program for proving.
        let (pk, vk) = client.setup(CYLEND_ELF);

        // Generate the proof
        let proof = client
            .prove(&pk, &stdin)
            .run()
            .expect("failed to generate proof");

        println!("Successfully generated proof!");

        // Verify the proof.
        client.verify(&proof, &vk).expect("failed to verify proof");
        println!("Successfully verified proof!");
    }
}
