// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

import "forge-std/Script.sol";
import "forge-std/StdJson.sol";

import {CylendShieldedLending, PublicValuesStruct, Asset} from "../src/Cylend.sol";

/// @notice Script untuk deploy kontrak `CylendShieldedLending` ke jaringan (mis. Mantle Sepolia).
/// Script ini:
///  - Membaca vKey & oldRoot (initialRoot) dari `src/fixtures/groth16-fixture.json`.
///  - Membaca alamat verifier & token dari environment variables.
///
/// Environment variables yang dibaca:
///  - PRIVATE_KEY                   : private key deployer (tanpa tanda kutip).
///  - SP1_VERIFIER_GATEWAY_GROTH16 : alamat SP1 verifier gateway (Groth16) di chain tujuan.
///  - MNT_TOKEN                     : alamat ERC20 MNT (sementara bisa diisi alamat WMNT).
///  - WMNT_TOKEN                    : alamat ERC20 WMNT.
///  - USDC_TOKEN                    : alamat ERC20 USDC.
contract DeployCylend is Script {
    using stdJson for string;

    function run() external {
        // 1. Load env.
        uint256 deployerPrivateKey = vm.envUint("PRIVATE_KEY");
        address verifier = vm.envAddress("SP1_VERIFIER_GATEWAY_GROTH16");
        address mnt = vm.envAddress("MNT_TOKEN");
        address wmnt = vm.envAddress("WMNT_TOKEN");
        address usdc = vm.envAddress("USDC_TOKEN");

        // 2. Baca fixture Groth16 untuk mendapatkan vKey & initial root (oldRoot).
        string memory root = vm.projectRoot();
        string memory path = string.concat(root, "/src/fixtures/groth16-fixture.json");
        string memory json = vm.readFile(path);

        // vKey dan oldRoot diserialisasi sebagai hex-string "0x...".
        bytes32 programVKey = json.readBytes32(".vkey");

        // initialRoot kita set ke oldRoot dari fixture, supaya applyProof pertama
        // dengan fixture yang sama tidak revert.
        bytes32 initialRoot = json.readBytes32(".oldRoot");

        vm.startBroadcast(deployerPrivateKey);

        CylendShieldedLending cylend =
            new CylendShieldedLending(verifier, programVKey, initialRoot, mnt, wmnt, usdc);

        vm.stopBroadcast();

        // Alamat kontrak dapat dilihat di output transaksi deploy.
    }
}

