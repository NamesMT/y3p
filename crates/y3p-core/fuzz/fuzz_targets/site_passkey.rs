#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    y3p_core_fuzz::site_passkey(data);
});
