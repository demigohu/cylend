# Cylend Shielded Lending (Mantle Sepolia)

Repositori ini memuat implementasi end-to-end untuk protokol **Cylend**, sebuah
private lending/borrowing ala Aave yang dibangun di atas
[Succinct SP1 zkVM](https://github.com/succinctlabs/sp1) dan ditujukan untuk
deploy di Mantle Sepolia. Proyek ini dimulai dari template SP1 resmi dan telah
diganti seluruhnya dari contoh Fibonacci menjadi workflow Cylend.

## Arsitektur singkat

- **Rust zkVM (`lib/`, `program/`)**  
  Menjalankan logika `LendingNote` (multi-asset collateral & debt), menghitung
  health factor secara privat, serta mengeluarkan public values yang kompatibel
  dengan Solidity (`oldRoot`, `newRoot`, `noteCommitmentNew`, `nullifierOld`,
  `opType`).

- **Solidity (`contracts/`)**  
  Kontrak `CylendShieldedLending` menyimpan vault ERC20 (MNT/WMNT/USDC),
  verification key SP1, Merkle root shielded state, dan peta nullifier.
  Fungsi `applyProof` memverifikasi bukti SP1, mengecek root/nullifier, lalu
  memperbarui state secara on-chain.

- **Rust backend (`backend/`)**  
  API Axum yang membungkus `ProverClient` SP1. Backend menerima permintaan
  operasi (deposit/borrow/withdraw demo), membangun stdin, mengeksekusi/ membuktikan
  program, lalu mengembalikan `proof` + `public_values` ke frontend/skrip.

- **TypeScript scripts (`scripts/`)**  
  Menggunakan `viem` untuk:
  1. Melakukan approve + `depositPublic` ke vault.
  2. Meminta proof ke backend.
  3. Mengirim `applyProof` ke kontrak di Mantle.

## Alur Supply / Borrow / Withdraw (versi teks)

1. **User connect wallet** ke dApp.
2. **Pilih aksi**: Supply, Borrow, atau Withdraw.
3. **Frontend** menampung input rahasia (jumlah, aset) tanpa mengirim nilai
   mentah ke kontrak.
4. **Backend SP1** membangun stdin (LendingNote lama, harga aset, config risiko)
   dan menghasilkan proof yang hanya mengekspose:
   - `oldRoot`, `newRoot`
   - `noteCommitmentNew`
   - `nullifierOld`
   - `opType`
5. **Kontrak Solidity** memverifikasi proof melalui SP1 Verifier Gateway,
   mengecek nullifier, lalu memperbarui `currentRoot`. Transfer token publik
   (deposit/borrow/withdraw) terjadi setelah proof valid.

### Statement ZK per aksi

- **Supply/Deposit**  
  “Ada `LendingNote` lama di `oldRoot`. Jika kita menambah collateral sebesar
  `amount` untuk `asset`, health factor hasil tetap ≥ ambang aman.
  Komitmen baru = `noteCommitmentNew`, root baru = `newRoot`.”

- **Borrow**  
  “Ada `LendingNote` lama di `oldRoot`. Menambah hutang `amount` di `asset`
  masih membuat health factor ≥ threshold. Komitmen & root baru sesuai output.”

- **Withdraw**  
  “Ada `LendingNote` lama di `oldRoot`. Mengurangi collateral `amount` untuk
  `asset` masih mempertahankan health factor ≥ threshold. Komitmen & root baru
  sesuai output.”

Semua perhitungan (collateral total USD, debt total USD, HF) berlangsung privat
di SP1; on-chain hanya melihat root & nullifier. Ini menjaga kerahasiaan posisi
user walaupun deposit token ke vault masih terlihat (model hybrid).

## Requirements

- [Rust](https://rustup.rs/)
- [SP1](https://docs.succinct.xyz/docs/sp1/getting-started/install)

## Running the Project

There are 3 main ways to run this project: execute a program, generate a core proof, and
generate an EVM-compatible proof.

### Build the Program

The program is automatically built through `script/build.rs` when the script is built.

### Execute the Program

To run the program without generating a proof:

```sh
cd script
cargo run --release -- --execute
```

This will execute the program and display the output.

### Generate an SP1 Core Proof

To generate an SP1 [core proof](https://docs.succinct.xyz/docs/sp1/generating-proofs/proof-types#core-default) for your program:

```sh
cd script
cargo run --release -- --prove
```

### Generate an EVM-Compatible Proof

> [!WARNING]
> You will need at least 16GB RAM to generate a Groth16 or PLONK proof. View the [SP1 docs](https://docs.succinct.xyz/docs/sp1/getting-started/hardware-requirements#local-proving) for more information.

Generating a proof that is cheap to verify on the EVM (e.g. Groth16 or PLONK) is more intensive than generating a core proof.

To generate a Groth16 proof:

```sh
cd script
cargo run --release --bin evm -- --system groth16
```

To generate a PLONK proof:

```sh
cargo run --release --bin evm -- --system plonk
```

These commands will also generate fixtures that can be used to test the verification of SP1 proofs
inside Solidity.

### Retrieve the Verification Key

To retrieve your `programVKey` for your on-chain contract, run the following command in `script`:

```sh
cargo run --release --bin vkey
```

## Using the Prover Network

We highly recommend using the [Succinct Prover Network](https://docs.succinct.xyz/docs/network/introduction) for any non-trivial programs or benchmarking purposes. For more information, see the [key setup guide](https://docs.succinct.xyz/docs/network/developers/key-setup) to get started.

To get started, copy the example environment file:

```sh
cp .env.example .env
```

Then, set the `SP1_PROVER` environment variable to `network` and set the `NETWORK_PRIVATE_KEY`
environment variable to your whitelisted private key.

For example, to generate an EVM-compatible proof using the prover network, run the following
command:

```sh
SP1_PROVER=network NETWORK_PRIVATE_KEY=... cargo run --release --bin evm
```
