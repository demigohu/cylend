use sp1_build::build_program_with_args;

fn main() {
    // Bangun ELF untuk crate `program` sehingga macro `include_elf!` dapat
    // menemukan environment variable `SP1_ELF_cylend-program`.
    build_program_with_args("../program", Default::default());
}
