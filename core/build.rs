fn main() {
    // The activation public key is baked in at build time (GitHub sets it from a repo variable).
    println!("cargo:rerun-if-env-changed=MIKRAZE_ACTIVATION_PUBKEY");
}
