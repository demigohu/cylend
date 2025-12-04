// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

import {ISP1Verifier} from "@sp1-contracts/ISP1Verifier.sol";

interface IERC20 {
    function transferFrom(address from, address to, uint256 value) external returns (bool);
    function transfer(address to, uint256 value) external returns (bool);
}

/// @notice Public values yang dikomit oleh program SP1 `cylend-program`.
/// Harus sama persis dengan `PublicValuesStruct` di crate `cylend-lib`.
struct PublicValuesStruct {
    bytes32 oldRoot;
    bytes32 newRoot;
    bytes32 noteCommitmentNew;
    bytes32 nullifierOld;
    uint8 opType;
}

/// @notice Enum aset yang harus konsisten dengan enum `Asset` di sisi SP1.
enum Asset {
    Mnt,
    Wmnt,
    Usdc
}

/// @title CylendShieldedLending
/// @notice Kontrak ini:
///         - menyimpan root state privat (commitment tree) dari posisi lending,
///         - menyimpan nullifier yang sudah terpakai,
///         - menjadi vault ERC20 untuk MNT / WMNT / USDC,
///         - memverifikasi proof SP1 dan meng-update root berdasarkan public values.
/// @dev Untuk menjaga desain tetap modular, kontrak ini BELUM memaksa hubungan
///      langsung antara jumlah ERC20 yang berpindah dan perubahan di note; hal
///      itu akan ditangani di level protokol / off-chain relayer.
contract CylendShieldedLending {
    /// @notice Alamat kontrak SP1 verifier (gateway atau verifier versi spesifik).
    address public immutable verifier;

    /// @notice Verification key untuk program `cylend-program`.
    bytes32 public immutable programVKey;

    /// @notice Root Merkle state saat ini yang dianggap valid on-chain.
    bytes32 public currentRoot;

    /// @notice Nullifier yang sudah pernah digunakan (untuk cegah double-spend).
    mapping(bytes32 => bool) public nullifiers;

    /// @notice Alamat token yang didukung.
    IERC20 public immutable mnt;
    IERC20 public immutable wmnt;
    IERC20 public immutable usdc;

    /// @notice Event saat state berhasil di-update oleh proof yang valid.
    event StateUpdated(
        bytes32 indexed oldRoot, bytes32 indexed newRoot, bytes32 noteCommitmentNew, bytes32 nullifierOld, uint8 opType
    );

    constructor(
        address _verifier,
        bytes32 _programVKey,
        bytes32 _initialRoot,
        address _mnt,
        address _wmnt,
        address _usdc
    ) {
        verifier = _verifier;
        programVKey = _programVKey;
        currentRoot = _initialRoot;
        mnt = IERC20(_mnt);
        wmnt = IERC20(_wmnt);
        usdc = IERC20(_usdc);
    }

    /// @notice Helper untuk mapping enum Asset -> IERC20.
    function _tokenOf(Asset asset) internal view returns (IERC20) {
        if (asset == Asset.Mnt) return mnt;
        if (asset == Asset.Wmnt) return wmnt;
        return usdc;
    }

    /// @notice Deposit aset secara publik ke vault.
    /// @dev Ini adalah on-ramp dari dunia publik ke shielded pool. Hubungannya
    ///      dengan perubahan note di SP1 harus dijaga oleh relayer / off-chain
    ///      logic yang membuat proof.
    function depositPublic(Asset asset, uint256 amount) external {
        require(amount > 0, "Cylend: zero amount");
        IERC20 token = _tokenOf(asset);
        require(token.transferFrom(msg.sender, address(this), amount), "Cylend: deposit failed");
    }

    /// @notice Withdraw aset dari vault ke address publik.
    /// @dev Untuk keamanan penuh, real protocol seharusnya mensyaratkan proof
    ///      SP1 yang menunjukkan bahwa note di dalam state memang mengurangi
    ///      saldo user. Di sini hanya disediakan primitive dasar.
    function withdrawPublic(Asset asset, uint256 amount, address to) external {
        require(amount > 0, "Cylend: zero amount");
        require(to != address(0), "Cylend: zero address");
        IERC20 token = _tokenOf(asset);
        require(token.transfer(to, amount), "Cylend: withdraw failed");
    }

    /// @notice Terapkan satu proof SP1 untuk meng-update root lending privat.
    /// @param _publicValues bytes ABI-encoded dari `PublicValuesStruct`.
    /// @param _proofBytes proof SP1 (bisa core-wrapped Groth16/Plonk, tergantung sistem).
    function applyProof(bytes calldata _publicValues, bytes calldata _proofBytes) external {
        // 1. Verifikasi proof menggunakan kontrak SP1.
        ISP1Verifier(verifier).verifyProof(programVKey, _publicValues, _proofBytes);

        // 2. Decode public values.
        PublicValuesStruct memory pv = abi.decode(_publicValues, (PublicValuesStruct));

        // 3. Pastikan root lama cocok dengan state on-chain.
        require(pv.oldRoot == currentRoot, "Cylend: invalid old root");

        // 4. Cek nullifier belum pernah dipakai.
        require(!nullifiers[pv.nullifierOld], "Cylend: nullifier already used");
        nullifiers[pv.nullifierOld] = true;

        // 5. Update root ke nilai baru.
        currentRoot = pv.newRoot;

        emit StateUpdated(pv.oldRoot, pv.newRoot, pv.noteCommitmentNew, pv.nullifierOld, pv.opType);
    }
}

