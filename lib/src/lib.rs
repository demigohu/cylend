use alloy_sol_types::sol;
use blake3;

/// Solidity-compatible types used by the lending shielded pool.
///
/// These structs define the public values that will be committed by the SP1
/// program and later decoded inside Solidity.
sol! {
    /// Public values for a single lending state transition proven inside SP1.
    ///
    /// - `oldRoot` / `newRoot`: Merkle root of the shielded lending state
    ///   (tree of note commitments) before and after the transition.
    /// - `noteCommitmentNew`: commitment of the new `LendingNote`.
    /// - `nullifierOld`: nullifier for the previous note, used to prevent
    ///   double-spending.
    /// - `opType`: high-level operation type (deposit / borrow / repay / liquidate).
    struct PublicValuesStruct {
        bytes32 oldRoot;
        bytes32 newRoot;
        bytes32 noteCommitmentNew;
        bytes32 nullifierOld;
        uint8 opType;
    }

    /// A minimal view of a lending note to be mirrored in Solidity if needed.
    ///
    /// The full note (including secret values) will live in the SP1 program;
    /// Solidity typically only works with the commitment and not the raw fields.
    struct LendingNoteSol {
        bytes32 ownerId;
        uint128 collateralMnt;
        uint128 collateralWmnt;
        uint128 collateralUsdc;
        uint128 debtMnt;
        uint128 debtWmnt;
        uint128 debtUsdc;
        uint128 nonce;
    }
}

/// Rust-side representation of a lending note.
///
/// This is the structure the SP1 program will manipulate directly. It mirrors
/// the Solidity view but uses native Rust types and can be extended with
/// helper methods later (e.g. health factor checks, interest accrual).
#[derive(Clone, Debug)]
pub struct LendingNote {
    pub owner_id: [u8; 32],
    pub collateral_mnt: u128,
    pub collateral_wmnt: u128,
    pub collateral_usdc: u128,
    pub debt_mnt: u128,
    pub debt_wmnt: u128,
    pub debt_usdc: u128,
    pub nonce: u128,
}

/// High-level operation type for a lending state transition.
#[repr(u8)]
#[derive(Copy, Clone, Debug)]
pub enum OpType {
    Deposit = 0,
    Borrow = 1,
    Repay = 2,
    Liquidate = 3,
}

impl From<OpType> for u8 {
    fn from(op: OpType) -> Self {
        op as u8
    }
}

/// Aset yang didukung oleh protokol lending.
#[repr(u8)]
#[derive(Copy, Clone, Debug)]
pub enum Asset {
    Mnt = 0,
    Wmnt = 1,
    Usdc = 2,
}

impl Asset {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Asset::Mnt),
            1 => Some(Asset::Wmnt),
            2 => Some(Asset::Usdc),
            _ => None,
        }
    }
}

/// Konfigurasi risiko per aset (nilai disimpan dalam basis poin).
#[derive(Copy, Clone, Debug)]
pub struct ReserveConfig {
    /// Loan-to-value maksimum (dalam bps, mis. 7000 = 70%).
    pub ltv_bps: u16,
    /// Ambang likuidasi (dalam bps).
    pub liquidation_threshold_bps: u16,
}

/// Harga aset dalam satuan USD dengan skala 1e18.
#[derive(Copy, Clone, Debug)]
pub struct Prices {
    pub mnt_price_e18: u128,
    pub wmnt_price_e18: u128,
    pub usdc_price_e18: u128,
}

/// Kedalaman Merkle tree yang digunakan untuk state note.
pub const MERKLE_DEPTH: usize = 16;

/// Hitung commitment untuk sebuah `LendingNote` menggunakan BLAKE3.
pub fn note_commitment(note: &LendingNote) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&note.owner_id);
    hasher.update(&note.collateral_mnt.to_be_bytes());
    hasher.update(&note.collateral_wmnt.to_be_bytes());
    hasher.update(&note.collateral_usdc.to_be_bytes());
    hasher.update(&note.debt_mnt.to_be_bytes());
    hasher.update(&note.debt_wmnt.to_be_bytes());
    hasher.update(&note.debt_usdc.to_be_bytes());
    hasher.update(&note.nonce.to_be_bytes());
    hasher.finalize().as_bytes().clone()
}

/// Hitung nullifier untuk sebuah pasangan (owner_id, nonce).
pub fn nullifier(owner_id: [u8; 32], nonce: u128) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&owner_id);
    hasher.update(&nonce.to_be_bytes());
    hasher.finalize().as_bytes().clone()
}

/// Hash dua node Merkle menjadi parent menggunakan BLAKE3.
pub fn merkle_hash(left: [u8; 32], right: [u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&left);
    hasher.update(&right);
    hasher.finalize().as_bytes().clone()
}

/// Hitung root Merkle dari sebuah leaf, index dan path saudara-saudara.
pub fn compute_merkle_root(leaf: [u8; 32], leaf_index: u32, siblings: &[[u8; 32]]) -> [u8; 32] {
    assert!(
        siblings.len() == MERKLE_DEPTH,
        "expected {} siblings, got {}",
        MERKLE_DEPTH,
        siblings.len()
    );
    let mut acc = leaf;
    for (level, sibling) in siblings.iter().enumerate() {
        let bit = (leaf_index >> level) & 1;
        if bit == 0 {
            acc = merkle_hash(acc, *sibling);
        } else {
            acc = merkle_hash(*sibling, acc);
        }
    }
    acc
}

impl LendingNote {
    /// Hitung total nilai collateral (dalam USD 1e18) menggunakan harga & threshold likuidasi.
    pub fn total_collateral_usd(
        &self,
        prices: Prices,
        cfg_mnt: ReserveConfig,
        cfg_wmnt: ReserveConfig,
        cfg_usdc: ReserveConfig,
    ) -> u128 {
        let mnt = self
            .collateral_mnt
            .saturating_mul(prices.mnt_price_e18)
            .saturating_mul(cfg_mnt.liquidation_threshold_bps as u128)
            / 10_000;
        let wmnt = self
            .collateral_wmnt
            .saturating_mul(prices.wmnt_price_e18)
            .saturating_mul(cfg_wmnt.liquidation_threshold_bps as u128)
            / 10_000;
        let usdc = self
            .collateral_usdc
            .saturating_mul(prices.usdc_price_e18)
            .saturating_mul(cfg_usdc.liquidation_threshold_bps as u128)
            / 10_000;
        mnt.saturating_add(wmnt).saturating_add(usdc)
    }

    /// Hitung total nilai debt (dalam USD 1e18).
    pub fn total_debt_usd(&self, prices: Prices) -> u128 {
        let mnt = self.debt_mnt.saturating_mul(prices.mnt_price_e18);
        let wmnt = self.debt_wmnt.saturating_mul(prices.wmnt_price_e18);
        let usdc = self.debt_usdc.saturating_mul(prices.usdc_price_e18);
        mnt.saturating_add(wmnt).saturating_add(usdc)
    }

    /// Cek apakah health factor setelah operasi masih >= 1.
    ///
    /// HF = totalCollateralUSD / totalDebtUSD. Jika tidak ada debt, dianggap
    /// sangat sehat (HF = +inf).
    pub fn is_healthy(
        &self,
        prices: Prices,
        cfg_mnt: ReserveConfig,
        cfg_wmnt: ReserveConfig,
        cfg_usdc: ReserveConfig,
    ) -> bool {
        let total_debt = self.total_debt_usd(prices);
        if total_debt == 0 {
            return true;
        }
        let total_coll = self.total_collateral_usd(prices, cfg_mnt, cfg_wmnt, cfg_usdc);
        // HF >= 1 artinya total_coll >= total_debt.
        total_coll >= total_debt
    }

    /// Terapkan operasi lending sederhana ke note ini dan kembalikan note baru.
    ///
    /// - Deposit: menambah collateral_x.
    /// - Borrow: menambah debt_x (dengan cek HF).
    /// - Repay: mengurangi debt_x.
    /// - Liquidate: sementara belum diimplementasi penuh.
    pub fn apply_operation(
        &self,
        op: OpType,
        asset: Asset,
        amount: u128,
        prices: Prices,
        cfg_mnt: ReserveConfig,
        cfg_wmnt: ReserveConfig,
        cfg_usdc: ReserveConfig,
    ) -> Self {
        let mut next = self.clone();

        match (op, asset) {
            (OpType::Deposit, Asset::Mnt) => {
                next.collateral_mnt = next.collateral_mnt.saturating_add(amount);
            }
            (OpType::Deposit, Asset::Wmnt) => {
                next.collateral_wmnt = next.collateral_wmnt.saturating_add(amount);
            }
            (OpType::Deposit, Asset::Usdc) => {
                next.collateral_usdc = next.collateral_usdc.saturating_add(amount);
            }
            (OpType::Borrow, Asset::Mnt) => {
                next.debt_mnt = next.debt_mnt.saturating_add(amount);
            }
            (OpType::Borrow, Asset::Wmnt) => {
                next.debt_wmnt = next.debt_wmnt.saturating_add(amount);
            }
            (OpType::Borrow, Asset::Usdc) => {
                next.debt_usdc = next.debt_usdc.saturating_add(amount);
    }
            (OpType::Repay, Asset::Mnt) => {
                next.debt_mnt = next.debt_mnt.saturating_sub(amount.min(next.debt_mnt));
            }
            (OpType::Repay, Asset::Wmnt) => {
                next.debt_wmnt = next.debt_wmnt.saturating_sub(amount.min(next.debt_wmnt));
            }
            (OpType::Repay, Asset::Usdc) => {
                next.debt_usdc = next.debt_usdc.saturating_sub(amount.min(next.debt_usdc));
            }
            (OpType::Liquidate, _) => {
                // Liquidasi tidak ditangani di sini; gunakan fungsi khusus.
                unreachable!("use apply_liquidation for liquidation operations");
            }
        }

        // Untuk MVP, paksa posisi akhir tetap sehat.
        assert!(
            next.is_healthy(prices, cfg_mnt, cfg_wmnt, cfg_usdc),
            "resulting position is not healthy"
        );

        next
    }

    /// Terapkan operasi likuidasi sederhana:
    ///
    /// - `debt_asset`: aset utang yang akan dibayar oleh liquidator.
    /// - `collateral_asset`: aset collateral yang akan diambil liquidator.
    /// - `debt_to_cover`: jumlah utang yang dibayar.
    ///
    /// Logika sederhana:
    /// - Harus HF awal < 1 (posisi tidak sehat).
    /// - Kurangi debt sesuai `debt_to_cover` (clamped ke outstanding debt).
    /// - Kurangi collateral dalam proporsi nilai yang sama (tanpa bonus untuk MVP).
    /// - HF akhir harus kembali sehat.
    pub fn apply_liquidation(
        &self,
        debt_asset: Asset,
        collateral_asset: Asset,
        debt_to_cover: u128,
        prices: Prices,
        cfg_mnt: ReserveConfig,
        cfg_wmnt: ReserveConfig,
        cfg_usdc: ReserveConfig,
    ) -> Self {
        // Posisi sebelum likuidasi harus tidak sehat.
        assert!(
            !self.is_healthy(prices, cfg_mnt, cfg_wmnt, cfg_usdc),
            "position is not liquidatable"
        );

        let mut next = self.clone();

        // 1. Kurangi debt.
        let mut actual_debt_covered = debt_to_cover;
        match debt_asset {
            Asset::Mnt => {
                actual_debt_covered = actual_debt_covered.min(next.debt_mnt);
                next.debt_mnt -= actual_debt_covered;
            }
            Asset::Wmnt => {
                actual_debt_covered = actual_debt_covered.min(next.debt_wmnt);
                next.debt_wmnt -= actual_debt_covered;
            }
            Asset::Usdc => {
                actual_debt_covered = actual_debt_covered.min(next.debt_usdc);
                next.debt_usdc -= actual_debt_covered;
            }
        }

        // 2. Hitung nilai utang yang dilunasi (dalam USD).
        let debt_price = match debt_asset {
            Asset::Mnt => prices.mnt_price_e18,
            Asset::Wmnt => prices.wmnt_price_e18,
            Asset::Usdc => prices.usdc_price_e18,
        };
        let covered_value_usd = actual_debt_covered.saturating_mul(debt_price);

        // 3. Konversi nilai USD tersebut ke jumlah collateral yang harus dilepas.
        let coll_price = match collateral_asset {
            Asset::Mnt => prices.mnt_price_e18,
            Asset::Wmnt => prices.wmnt_price_e18,
            Asset::Usdc => prices.usdc_price_e18,
        };

        let mut collateral_to_seize = if coll_price == 0 {
            0
        } else {
            covered_value_usd / coll_price
        };

        // Jangan ambil lebih dari collateral yang ada.
        match collateral_asset {
            Asset::Mnt => {
                collateral_to_seize = collateral_to_seize.min(next.collateral_mnt);
                next.collateral_mnt -= collateral_to_seize;
            }
            Asset::Wmnt => {
                collateral_to_seize = collateral_to_seize.min(next.collateral_wmnt);
                next.collateral_wmnt -= collateral_to_seize;
            }
            Asset::Usdc => {
                collateral_to_seize = collateral_to_seize.min(next.collateral_usdc);
                next.collateral_usdc -= collateral_to_seize;
            }
        }

        // Posisi sesudah likuidasi harus sehat.
        assert!(
            next.is_healthy(prices, cfg_mnt, cfg_wmnt, cfg_usdc),
            "liquidation did not restore health factor"
        );

        next
    }
}
