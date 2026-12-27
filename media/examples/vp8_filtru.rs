//! Writes key frames with our encoder, with a loop filter in their headers, as IVF: a test of decoders only (the loop
//! filter is what they must apply). `cargo run --release --example vp8_filtru -- in.yuv width height frames out.ivf
//! simple(0/1) level sharpness quality`. `in.yuv` holds I420 frames one after the other.

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let raw = std::fs::read(&a[1]).expect("readable");
    let (w, h, n): (usize, usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let mut enc = cyber_media::vp8::Encoder::new(w as u32, h as u32, a[9].parse().unwrap()).expect("a size");
    enc.header_filter = (a[6] == "1", a[7].parse().unwrap(), a[8].parse().unwrap());
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let size = w * h + 2 * cw * ch;
    let mut out = Vec::new();
    out.extend(b"DKIF");
    out.extend(0u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend(b"VP80");
    out.extend((w as u16).to_le_bytes());
    out.extend((h as u16).to_le_bytes());
    out.extend([10u32, 1, n as u32, 0].iter().flat_map(|v| v.to_le_bytes()));
    for i in 0..n {
        let f = &raw[i * size..(i + 1) * size];
        let frame = enc.encode(&f[..w * h], &f[w * h..w * h + cw * ch], &f[w * h + cw * ch..]).expect("a frame");
        out.extend((frame.len() as u32).to_le_bytes());
        out.extend((i as u64).to_le_bytes());
        out.extend(&frame);
    }
    std::fs::write(&a[5], out).expect("writable");
}
