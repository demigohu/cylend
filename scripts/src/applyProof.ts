import "dotenv/config";
import { createWalletClient, http, Hex, Address } from "viem";
import { privateKeyToAccount } from "viem/accounts";
import { defineChain } from "viem";
import { cylendAbi } from "./abi";

// Mantle Sepolia chain config (kalau belum ada di viem/chains bawaan)
export const mantleSepolia = defineChain({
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
  "0x255CAA57146CC2120D76Bb7fAe8d4000Fd62f0de") as Address;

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
  if (!privateKey) {
    throw new Error("Env PRIVATE_KEY belum di-set");
  }

  const account = privateKeyToAccount(privateKey);

  const client = createWalletClient({
    account,
    chain: mantleSepolia,
    transport: http(),
  });

  // 1. Panggil backend untuk generate proof
  const amountWei = process.env.AMOUNT_WEI || "10000000"; // default 1e18

  const body: GenerateProofRequest = {
    op: 2, // Deposit
    asset: Asset.Usdc,
    amount: amountWei,
  };

  console.log("Calling backend:", BACKEND_URL, "body:", body);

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

  // 2. Kirim tx applyProof ke kontrak Cylend
  const hash = await client.writeContract({
    address: CYLEND_ADDRESS,
    abi: cylendAbi,
    functionName: "applyProof",
    args: [public_values, proof],
  });

  console.log("applyProof tx hash:", hash);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});


