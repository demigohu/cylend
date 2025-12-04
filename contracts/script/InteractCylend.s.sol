// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

import "forge-std/Script.sol";
import "forge-std/StdJson.sol";

import {CylendShieldedLending, PublicValuesStruct, Asset} from "../src/Cylend.sol";

interface IERC20 {
    function approve(address spender, uint256 value) external returns (bool);
}

/// @notice Script end-to-end:
///  - Optionally deposit WMNT/USDC ke vault Cylend.
///  - Membaca fixture Groth16 dari `src/fixtures/groth16-fixture.json`.
///  - Memanggil `applyProof(publicValues, proof)` pada kontrak Cylend yang sudah di-deploy.
///
/// Env vars:
///  - PRIVATE_KEY         : private key EOA yang akan mengirim tx.
///  - CYLEND_ADDRESS      : alamat kontrak CylendShieldedLending yang sudah di-deploy.
///  - MNT_TOKEN           : alamat ERC20 untuk MNT (boleh WMNT).
///  - DEPOSIT_AMOUNT      : (opsional) jumlah deposit sebelum applyProof (default 0 = skip).
contract InteractCylend is Script {
    using stdJson for string;

    function run() external {
        uint256 deployerPrivateKey = vm.envUint("PRIVATE_KEY");
        address cylendAddr = vm.envAddress("CYLEND_ADDRESS");

        // Opsional: lakukan deposit publik sebelum applyProof.
        uint256 depositAmount = vm.envOr("DEPOSIT_AMOUNT", uint256(0));
        address mntToken = vm.envAddress("MNT_TOKEN");

        // Baca fixture untuk mendapatkan publicValues dan proof nyata.
        string memory root = vm.projectRoot();
        string memory path = string.concat(root, "/src/fixtures/groth16-fixture.json");
        string memory json = vm.readFile(path);

        bytes memory publicValues = abi.decode(json.parseRaw(".publicValues"), (bytes));
        bytes memory proof = abi.decode(json.parseRaw(".proof"), (bytes));

        vm.startBroadcast(deployerPrivateKey);

        CylendShieldedLending cylend = CylendShieldedLending(cylendAddr);

        if (depositAmount > 0) {
            IERC20 token = IERC20(mntToken);
            require(token.approve(cylendAddr, depositAmount), "approve failed");
            cylend.depositPublic(Asset.Mnt, depositAmount);
        }

        // Terapkan satu transition lending yang sudah dibuktikan di SP1.
        cylend.applyProof(publicValues, proof);

        vm.stopBroadcast();
    }
}


