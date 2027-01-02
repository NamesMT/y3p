//! Writes the Kotlin side of the library: see `scripts/bindings.mjs`.

fn main() {
    uniffi::uniffi_bindgen_main();
}
