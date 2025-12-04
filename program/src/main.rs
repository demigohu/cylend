//! Lending shielded pool SP1 program.
//!
//! Program ini akan menjalankan logika lending/borrowing privat untuk
//! shielded pool. Saat ini baru menyiapkan bentuk public values dan alur IO
//! minimal supaya pipeline proving & integrasi Solidity sudah jelas.

// These two lines are necessary for the program to properly compile.
//
// Under the hood, we wrap your main function with some extra code so that it behaves properly
// inside the zkVM.
#![no_main]
sp1_zkvm::entrypoint!(main);

use alloy_sol_types::SolType;
use cylend_lib::{
    compute_merkle_root, note_commitment, nullifier, Asset, LendingNote, OpType, Prices,
    PublicValuesStruct, ReserveConfig, MERKLE_DEPTH,
};

pub fn main() {
    // TODO: ganti placeholder ini dengan logika penuh state transition lending.
    //
    // Sementara ini, kita hanya baca input minimal untuk mengisi
    // `PublicValuesStruct` dan meng-commit-nya. Hal ini sudah cukup untuk
    // menghubungkan SP1 dengan kontrak Solidity di tahap berikutnya.

    // Input publik yang dibaca dari prover:
    // - leaf_index: posisi note dalam Merkle tree.
    // - op_type_raw: jenis operasi tingkat tinggi.
    // - asset_raw: aset yang terlibat.
    // - amount: jumlah aset.
    let leaf_index = sp1_zkvm::io::read::<u32>();
    let op_type_raw = sp1_zkvm::io::read::<u8>();
    let asset_raw = sp1_zkvm::io::read::<u8>();
    let amount = sp1_zkvm::io::read::<u128>();

    // Harga aset dan konfigurasi risiko (bisa dianggap public constants di banyak
    // deployment, tapi di sini dibaca dari prover untuk fleksibilitas).
    let prices = Prices {
        mnt_price_e18: sp1_zkvm::io::read::<u128>(),
        wmnt_price_e18: sp1_zkvm::io::read::<u128>(),
        usdc_price_e18: sp1_zkvm::io::read::<u128>(),
    };
    let cfg_mnt = ReserveConfig {
        ltv_bps: sp1_zkvm::io::read::<u16>(),
        liquidation_threshold_bps: sp1_zkvm::io::read::<u16>(),
    };
    let cfg_wmnt = ReserveConfig {
        ltv_bps: sp1_zkvm::io::read::<u16>(),
        liquidation_threshold_bps: sp1_zkvm::io::read::<u16>(),
    };
    let cfg_usdc = ReserveConfig {
        ltv_bps: sp1_zkvm::io::read::<u16>(),
        liquidation_threshold_bps: sp1_zkvm::io::read::<u16>(),
    };

    // Note lama (posisi user) sebagai witness privat.
    let note = LendingNote {
        owner_id: sp1_zkvm::io::read::<[u8; 32]>(),
        collateral_mnt: sp1_zkvm::io::read::<u128>(),
        collateral_wmnt: sp1_zkvm::io::read::<u128>(),
        collateral_usdc: sp1_zkvm::io::read::<u128>(),
        debt_mnt: sp1_zkvm::io::read::<u128>(),
        debt_wmnt: sp1_zkvm::io::read::<u128>(),
        debt_usdc: sp1_zkvm::io::read::<u128>(),
        nonce: sp1_zkvm::io::read::<u128>(),
    };

    // Konversi ke enum untuk pemrosesan internal.
    let op_type = match op_type_raw {
        0 => OpType::Deposit,
        1 => OpType::Borrow,
        2 => OpType::Repay,
        3 => OpType::Liquidate,
        _ => OpType::Deposit,
    };
    let asset = Asset::from_u8(asset_raw).expect("invalid asset id");

    // Siblings Merkle path dari leaf ke root.
    let mut siblings = Vec::<[u8; 32]>::with_capacity(MERKLE_DEPTH);
    for _ in 0..MERKLE_DEPTH {
        siblings.push(sp1_zkvm::io::read::<[u8; 32]>());
    }

    // 1. Hitung commitment note lama dan root lama dari path.
    let old_commitment = note_commitment(&note);
    let old_root = compute_merkle_root(old_commitment, leaf_index, &siblings);

    // 2. Terapkan operasi ke note dan pastikan posisi akhir valid.
    let new_note = match op_type {
        OpType::Liquidate => {
            // Liquidasi butuh informasi aset collateral tambahan.
            let collateral_asset_raw = sp1_zkvm::io::read::<u8>();
            let collateral_asset =
                Asset::from_u8(collateral_asset_raw).expect("invalid collateral asset id");
            note.apply_liquidation(
                asset,
                collateral_asset,
                amount,
                prices,
                cfg_mnt,
                cfg_wmnt,
                cfg_usdc,
            )
        }
        _ => note.apply_operation(op_type, asset, amount, prices, cfg_mnt, cfg_wmnt, cfg_usdc),
    };

    // 3. Hitung commitment note baru dan root baru.
    let new_commitment = note_commitment(&new_note);
    let new_root = compute_merkle_root(new_commitment, leaf_index, &siblings);

    // 4. Hitung nullifier untuk note lama.
    let nullifier_old = nullifier(note.owner_id, note.nonce);

    // Encode nilai publik ke dalam struct Solidity-compatible.
    let public = PublicValuesStruct {
        oldRoot: old_root.into(),
        newRoot: new_root.into(),
        noteCommitmentNew: new_commitment.into(),
        nullifierOld: nullifier_old.into(),
        opType: op_type_raw,
    };
    let bytes = PublicValuesStruct::abi_encode(&public);

    // Commit ke public values. Proof akhir akan berkomitmen ke bytes ini.
    sp1_zkvm::io::commit_slice(&bytes);
}
