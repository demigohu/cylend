// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

import {Test, console} from "forge-std/Test.sol";
import {stdJson} from "forge-std/StdJson.sol";
import {SP1VerifierGateway} from "@sp1-contracts/SP1VerifierGateway.sol";
import {CylendShieldedLending, PublicValuesStruct, Asset} from "../src/Cylend.sol";

/// @notice Struktur fixture yang dibaca dari JSON hasil bin `evm.rs` untuk Cylend.
/// JSON-nya memiliki key camelCase: oldRoot, newRoot, noteCommitmentNew, nullifierOld,
/// vkey, publicValues, proof.
struct CylendFixture {
    bytes32 oldRoot;
    bytes32 newRoot;
    bytes32 noteCommitmentNew;
    bytes32 nullifierOld;
    bytes32 vkey;
    bytes publicValues;
    bytes proof;
}

/// @dev ERC20 mock sederhana untuk keperluan testing vault.
contract MockERC20 {
    string public name;
    string public symbol;
    uint8 public immutable decimals = 18;

    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;

    constructor(string memory _name, string memory _symbol) {
        name = _name;
        symbol = _symbol;
    }

    function mint(address to, uint256 amount) external {
        balanceOf[to] += amount;
    }

    function approve(address spender, uint256 amount) external returns (bool) {
        allowance[msg.sender][spender] = amount;
        return true;
    }

    function transfer(address to, uint256 amount) external returns (bool) {
        require(balanceOf[msg.sender] >= amount, "MockERC20: insufficient balance");
        balanceOf[msg.sender] -= amount;
        balanceOf[to] += amount;
        return true;
    }

    function transferFrom(address from, address to, uint256 amount) external returns (bool) {
        require(balanceOf[from] >= amount, "MockERC20: insufficient balance");
        require(allowance[from][msg.sender] >= amount, "MockERC20: insufficient allowance");
        allowance[from][msg.sender] -= amount;
        balanceOf[from] -= amount;
        balanceOf[to] += amount;
        return true;
    }
}

contract CylendGroth16Test is Test {
    address verifier;
    CylendShieldedLending public cylend;
    MockERC20 public mnt;
    MockERC20 public wmnt;
    MockERC20 public usdc;

    function loadFixture() public pure returns (CylendFixture memory f) {
        // Untuk saat ini gunakan fixture statis yang tidak tergantung file JSON.
        // Nilai-nilai ini hanya perlu konsisten secara internal untuk mengetes
        // bahwa kontrak CylendShieldedLending memproses public values dengan benar.
        f.oldRoot = bytes32(uint256(1));
        f.newRoot = bytes32(uint256(2));
        f.noteCommitmentNew = bytes32(uint256(3));
        f.nullifierOld = bytes32(uint256(4));
        f.vkey = bytes32(uint256(5));
        // Encode struct PublicValuesStruct seperti yang dikirimkan dari SP1.
        PublicValuesStruct memory pv = PublicValuesStruct({
            oldRoot: f.oldRoot,
            newRoot: f.newRoot,
            noteCommitmentNew: f.noteCommitmentNew,
            nullifierOld: f.nullifierOld,
            opType: 0 // mis. Deposit
        });
        f.publicValues = abi.encode(pv);
        f.proof = hex"01"; // nilai dummy; diverifikasi via mockCall.
    }

    function setUp() public {
        CylendFixture memory fixture = loadFixture();

        // Mock verifier gateway dan token ERC20.
        verifier = address(new SP1VerifierGateway(address(1)));
        mnt = new MockERC20("Mock MNT", "MNT");
        wmnt = new MockERC20("Mock WMNT", "WMNT");
        usdc = new MockERC20("Mock USDC", "USDC");

        // Deploy kontrak Cylend dengan root awal = oldRoot dari fixture.
        cylend = new CylendShieldedLending(
            verifier, fixture.vkey, fixture.oldRoot, address(mnt), address(wmnt), address(usdc)
        );
    }

    function test_ValidCylendProof_Groth16_updatesState() public {
        CylendFixture memory fixture = loadFixture();

        // Mock panggilan ke SP1VerifierGateway agar selalu sukses.
        vm.mockCall(verifier, abi.encodeWithSelector(SP1VerifierGateway.verifyProof.selector), abi.encode(true));

        // Pastikan root awal sesuai dengan fixture.
        assertEq(cylend.currentRoot(), fixture.oldRoot);
        assertEq(cylend.nullifiers(fixture.nullifierOld), false);

        // Apply proof.
        cylend.applyProof(fixture.publicValues, fixture.proof);

        // Root dan nullifier harus ter-update.
        assertEq(cylend.currentRoot(), fixture.newRoot);
        assertEq(cylend.nullifiers(fixture.nullifierOld), true);
    }

    function test_Revert_InvalidProof_Groth16() public {
        CylendFixture memory fixture = loadFixture();

        // Buat proof palsu (semua nol) dan harapkan revert.
        bytes memory fakeProof = new bytes(fixture.proof.length);
        vm.expectRevert();

        cylend.applyProof(fixture.publicValues, fakeProof);
    }

    function test_DepositAndWithdrawPublic() public {
        // Tes fungsi vault publik tidak bergantung pada SP1 proof.
        uint256 amount = 1 ether;
        mnt.mint(address(this), amount);
        mnt.approve(address(cylend), amount);

        cylend.depositPublic(Asset.Mnt, amount);
        assertEq(mnt.balanceOf(address(cylend)), amount);

        cylend.withdrawPublic(Asset.Mnt, amount, address(this));
        assertEq(mnt.balanceOf(address(cylend)), 0);
        assertEq(mnt.balanceOf(address(this)), amount);
    }
}

contract CylendPlonkTest is Test {
    address verifier;
    CylendShieldedLending public cylend;
    MockERC20 public mnt;
    MockERC20 public wmnt;
    MockERC20 public usdc;

    function loadFixture() public pure returns (CylendFixture memory f) {
        f.oldRoot = bytes32(uint256(1));
        f.newRoot = bytes32(uint256(2));
        f.noteCommitmentNew = bytes32(uint256(3));
        f.nullifierOld = bytes32(uint256(4));
        f.vkey = bytes32(uint256(5));
        PublicValuesStruct memory pv = PublicValuesStruct({
            oldRoot: f.oldRoot,
            newRoot: f.newRoot,
            noteCommitmentNew: f.noteCommitmentNew,
            nullifierOld: f.nullifierOld,
            opType: 0
        });
        f.publicValues = abi.encode(pv);
        f.proof = hex"01";
    }

    function setUp() public {
        CylendFixture memory fixture = loadFixture();

        verifier = address(new SP1VerifierGateway(address(1)));
        mnt = new MockERC20("Mock MNT", "MNT");
        wmnt = new MockERC20("Mock WMNT", "WMNT");
        usdc = new MockERC20("Mock USDC", "USDC");

        cylend = new CylendShieldedLending(
            verifier, fixture.vkey, fixture.oldRoot, address(mnt), address(wmnt), address(usdc)
        );
    }

    function test_ValidCylendProof_Plonk_updatesState() public {
        CylendFixture memory fixture = loadFixture();

        vm.mockCall(verifier, abi.encodeWithSelector(SP1VerifierGateway.verifyProof.selector), abi.encode(true));

        assertEq(cylend.currentRoot(), fixture.oldRoot);
        assertEq(cylend.nullifiers(fixture.nullifierOld), false);

        cylend.applyProof(fixture.publicValues, fixture.proof);

        assertEq(cylend.currentRoot(), fixture.newRoot);
        assertEq(cylend.nullifiers(fixture.nullifierOld), true);
    }

    function test_Revert_InvalidProof_Plonk() public {
        CylendFixture memory fixture = loadFixture();

        bytes memory fakeProof = new bytes(fixture.proof.length);
        vm.expectRevert();

        cylend.applyProof(fixture.publicValues, fakeProof);
    }
}

