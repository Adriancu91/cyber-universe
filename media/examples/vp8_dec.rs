//! Decodes the VP8 frames of an IVF file into raw I420 (Y, U, V of each frame, one after the other), to compare with
//! another decoder: `cargo run --release --example vp8_dec -- film.ivf out.yuv`. Prints one line a frame.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let file = std::fs::read(&args[1]).expect("readable");
    let mut out = Vec::new();
    let mut dec = cyber_media::vp8_dec::Decoder::new();
    let mut at = u16::from_le_bytes([file[6], file[7]]) as usize;
    let mut n = 0;
    let mut kinds = [0u32; 8];
    while at + 12 <= file.len() {
        let len = u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let frame = &file[at + 12..(at + 12 + len).min(file.len())];
        at += 12 + len;
        match dec.decode(frame) {
            Ok(f) if !f.show => println!("{n}: hidden"),
            Ok(f) => {
                out.extend(&f.y);
                out.extend(&f.u);
                out.extend(&f.v);
                println!("{n}: {}x{} filter {} {} {} parts {} seg {}", f.width, f.height, if f.simple_filter { "simple" } else { "normal" }, f.filter_level, f.sharpness, f.partitions, f.segmented);
                kinds.iter_mut().zip(f.kinds).for_each(|(a, b)| *a += b);
            }
            Err(e) => println!("{n}: {e:?}"),
        }
        n += 1;
    }
    println!("kinds {}", kinds.map(|k| k.to_string()).join(" "));
    std::fs::write(&args[2], out).expect("writable");
}
