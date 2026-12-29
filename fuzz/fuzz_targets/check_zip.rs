//! Any bytes as an archive.
#![no_main]

mod shared;

libfuzzer_sys::fuzz_target!(|data: &[u8]| shared::check("a.zip", data));
