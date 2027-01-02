//! Writes the Kotlin side of the library: `kotlin-bindings generate <library> --language kotlin …`

fn main() {
    uniffi::uniffi_bindgen_main();
}
