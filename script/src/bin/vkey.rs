use sp1_sdk::{include_elf, network::NetworkMode, HashableKey, Prover, ProverClient};

/// The ELF (executable and linkable format) file for the Succinct RISC-V zkVM.
pub const CYLEND_ELF: &[u8] = include_elf!("cylend-program");

fn main() {
    // Gunakan Prover Network mainnet untuk setup VK.
    let prover = ProverClient::builder()
        .network_for(NetworkMode::Mainnet)
        .build();
    let (_, vk) = prover.setup(CYLEND_ELF);
    println!("{}", vk.bytes32());
}
