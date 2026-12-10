#![no_main]

//! Fuzz the encapsulated Pixel Data framing (PS3.5 Annex A.4).

use dcm4rs::{encaps, Endian};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    for endian in [Endian::Little, Endian::Big] {
        let _ = encaps::parse_basic_offsets(data, endian);
        let _ = encaps::parse_fragments(data, endian);
        let _ = encaps::generate_fragments(data, endian);
    }
    let _ = encaps::defragment(data);
});
