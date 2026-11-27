//! Development aid: decode an MP3 and report what the decoder says about it, and the frames our scanner sees.
//!   cargo run --release -p narrate-core --example decode_probe -- FILE.mp3
fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).expect("an MP3"));
    let stats = narrate_core::mp3::decode_with(&path, |_, _, _| {}).unwrap();
    println!("{stats:?}");
    let bytes = std::fs::read(&path).unwrap();
    let scan = narrate_core::mp3::scan(&bytes);
    println!("{scan:?}");
    let off = scan.id3v2_bytes;
    let h = &bytes[off..off + 4];
    println!("first frame header at {off}: {:08b} {:08b} {:08b} {:08b}", h[0], h[1], h[2], h[3]);
}
