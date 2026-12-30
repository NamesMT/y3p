#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    y3p_import_fuzz::grid(data);
});
