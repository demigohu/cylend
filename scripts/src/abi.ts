import { parseAbi } from "viem";

// ABI kontrak CylendShieldedLending (disalin dari deployment di Mantle)
export const cylendAbi = parseAbi([
  "constructor(address _verifier, bytes32 _programVKey, bytes32 _initialRoot, address _mnt, address _wmnt, address _usdc)",
  "event StateUpdated(bytes32 indexed oldRoot, bytes32 indexed newRoot, bytes32 noteCommitmentNew, bytes32 nullifierOld, uint8 opType)",
  "function applyProof(bytes _publicValues, bytes _proofBytes) external",
  "function currentRoot() external view returns (bytes32)",
  "function depositPublic(uint8 asset, uint256 amount) external",
  "function mnt() external view returns (address)",
  "function nullifiers(bytes32) external view returns (bool)",
  "function programVKey() external view returns (bytes32)",
  "function usdc() external view returns (address)",
  "function verifier() external view returns (address)",
  "function withdrawPublic(uint8 asset, uint256 amount, address to) external",
  "function wmnt() external view returns (address)"
]);

// ABI minimal ERC20 (approve/balanceOf) untuk testing deposit/withdraw publik
export const erc20Abi = parseAbi([
  "function approve(address spender, uint256 amount) external returns (bool)",
  "function balanceOf(address owner) external view returns (uint256)"
]);


