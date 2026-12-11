use divoom_core::display::{Compressor, ZstdCompressor};
fn main() {
    let raw: Vec<u8> = (0..160 * 128 * 3).map(|i| ((i / 3) % 251) as u8).collect();
    std::fs::write("/tmp/interop/raw.bin", &raw).unwrap();
    let out = ZstdCompressor::default().compress(&raw).unwrap();
    std::fs::write("/tmp/interop/rust.zst", &out).unwrap();
    println!("rust compressed: {} bytes", out.len());
}
