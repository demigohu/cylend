import "dotenv/config";
import {
  createWalletClient,
  createPublicClient,
  http,
  Hex,
  Address,
  parseUnits,
} from "viem";
import { privateKeyToAccount } from "viem/accounts";
import { defineChain } from "viem";
import { cylendAbi, erc20Abi } from "./abi";

// Mantle Sepolia chain config
const mantleSepolia = defineChain({
  id: 5003,
  name: "Mantle Sepolia",
  network: "mantle-sepolia",
  nativeCurrency: { name: "Mantle", symbol: "MNT", decimals: 18 },
  rpcUrls: {
    default: {
      http: [process.env.MANTLE_SEPOLIA_RPC_URL || "https://rpc.sepolia.mantle.xyz"],
    },
  },
  blockExplorers: {
    default: {
      name: "MantleScan Sepolia",
      url: "https://sepolia.mantlescan.xyz",
    },
  },
});

// Backend Rust URL
const BACKEND_URL = process.env.BACKEND_URL || "http://localhost:8080";

// Alamat kontrak Cylend di Mantle Sepolia
const CYLEND_ADDRESS = (process.env.CYLEND_ADDRESS ||
  "0x255CAA57146CC2120D76Bb7fAe8d4000Fd62b3e6") as Address;

// Enum asset (harus match Solidity & SP1)
enum Asset {
  Mnt = 0,
  Wmnt = 1,
  Usdc = 2,
}

type GenerateProofRequest = {
  op: number;
  asset: number;
  amount: string;
};

type GenerateProofResponse = {
  public_values: Hex;
  proof: Hex;
};

async function main() {
  const privateKey = process.env.PRIVATE_KEY as Hex | undefined;
  if (!privateKey) throw new Error("Env PRIVATE_KEY belum di-set");

  const account = privateKeyToAccount(privateKey);

  const transport = http(process.env.MANTLE_SEPOLIA_RPC_URL || "https://rpc.sepolia.mantle.xyz");

  const client = createWalletClient({
    account,
    chain: mantleSepolia,
    transport,
  });

  const publicClient = createPublicClient({
    chain: mantleSepolia,
    transport,
  });

  const tokenAddress = process.env.TOKEN_ADDRESS as Address;
  if (!tokenAddress) throw new Error("Env TOKEN_ADDRESS belum di-set");

  const assetEnv = process.env.ASSET ?? "0"; // "0" | "1" | "2"
  const asset = Number(assetEnv) as Asset;

  const humanAmount = process.env.AMOUNT ?? "1"; // jumlah dalam satuan manusia, mis. "1.0"
  const decimals = Number(process.env.TOKEN_DECIMALS ?? "18"); // mis. 18 utk MNT/WMNT, 6 utk USDC
  const amount = parseUnits(humanAmount, decimals);

  console.log("Using account:", account.address);
  console.log("Token:", tokenAddress);
  console.log("Asset enum:", asset, "amount:", humanAmount, "decimals:", decimals);

  const getFreshNonce = async () =>
    publicClient.getTransactionCount({
      address: account.address,
      blockTag: "pending",
    });

  // 1) Approve token ke kontrak Cylend
  console.log("→ Approving token...");
  const approveHash = await client.writeContract({
    address: tokenAddress,
    abi: erc20Abi,
    functionName: "approve",
    args: [CYLEND_ADDRESS, amount],
    nonce: await getFreshNonce(),
  });
  console.log("approve tx:", approveHash);

  // Tunggu transaksi approve terselesaikan sebelum mengirim tx berikutnya,
  // untuk menghindari error 'replacement transaction underpriced' di L2.
  console.log("… waiting for approve confirmation");
  await publicClient.waitForTransactionReceipt({ hash: approveHash });

  // 2) Panggil depositPublic di kontrak Cylend
  console.log("→ Calling depositPublic...");
  const depositHash = await client.writeContract({
    address: CYLEND_ADDRESS,
    abi: cylendAbi,
    functionName: "depositPublic",
    args: [asset, amount],
    nonce: await getFreshNonce(),
  });
  console.log("depositPublic tx:", depositHash);

  // 3) Panggil backend untuk generate proof SP1
  const body: GenerateProofRequest = {
    op: 0, // 0 = Deposit
    asset,
    amount: amount.toString(), // kirim sebagai string decimal
  };

  console.log("→ Calling backend:", BACKEND_URL, "body:", body);
  const res = await fetch(`${BACKEND_URL}/generate-proof`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });

  if (!res.ok) {
    const text = await res.text();
    throw new Error(`Backend error ${res.status}: ${text}`);
  }

  const { public_values, proof }: GenerateProofResponse = await res.json();
  console.log("public_values:", public_values);
  console.log("proof:", proof);

  // 4) Kirim tx applyProof ke kontrak Cylend
  console.log("→ Calling applyProof...");
  const applyHash = await client.writeContract({
    address: CYLEND_ADDRESS,
    abi: cylendAbi,
    functionName: "applyProof",
    args: [public_values, proof],
    nonce: await getFreshNonce(),
  });

  console.log("applyProof tx hash:", applyHash);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});


