//! P6-399 step 1: 200 random screen pairs — the screen rebuilt from the tiles equals the second one, unchanged tiles are
//! not sent, the wire form round-trips, and malformed messages are refused.

use cyber_ecran::{Error, Frame, Screen, Tracker, TILE};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[test]
fn random_pairs_rebuild_exactly() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    for case in 0..200 {
        let (w, h) = (1 + r.below(300) as u32, 1 + r.below(200) as u32);
        let stride = w as usize + r.below(3) as usize;
        let mut a: Vec<u32> = (0..stride * h as usize).map(|_| r.next() as u32).collect();
        let mut t = Tracker::new(w, h);
        let mut s = Screen::new(w, h);
        let f1 = t.frame(&a, stride).unwrap();
        assert_eq!(f1.tiles.len() as u32, w.div_ceil(TILE) * h.div_ceil(TILE), "case {case}: first frame = every tile");
        s.apply(&Frame::decode(&f1.encode()).unwrap());
        // change a few rectangles (sometimes none)
        let mut touched = std::collections::BTreeSet::new();
        for _ in 0..r.below(4) {
            let (x0, y0) = (r.below(w as u64) as u32, r.below(h as u64) as u32);
            let (x1, y1) = ((x0 + 1 + r.below(40) as u32).min(w), (y0 + 1 + r.below(40) as u32).min(h));
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = &mut a[y as usize * stride + x as usize];
                    *p = p.wrapping_add(1 + r.below(1000) as u32);
                    touched.insert((x / TILE, y / TILE));
                }
            }
        }
        let f2 = t.frame(&a, stride).unwrap();
        assert_eq!(f2.number, f1.number + 1);
        assert_eq!(f2.tiles.len(), touched.len(), "case {case}: only the changed tiles");
        s.apply(&Frame::decode(&f2.encode()).unwrap());
        for y in 0..h as usize {
            assert_eq!(&s.pixels[y * w as usize..(y + 1) * w as usize], &a[y * stride..y * stride + w as usize], "case {case} row {y}");
        }
        // nothing changed → an empty frame; after reset → every tile again
        assert!(t.frame(&a, stride).unwrap().tiles.is_empty());
        t.reset();
        assert_eq!(t.frame(&a, stride).unwrap().tiles.len(), f1.tiles.len());
    }
}

#[test]
fn malformed_messages_are_refused() {
    let px: Vec<u32> = (0..100 * 70).collect();
    let good = Tracker::new(100, 70).frame(&px, 100).unwrap().encode();
    assert!(Frame::decode(&good).is_ok());
    assert_eq!(Frame::decode(b"XXXX"), Err(Error::Magic));
    for cut in [5, 20, 30, good.len() - 1] {
        assert_eq!(Frame::decode(&good[..cut]), Err(Error::Length), "cut at {cut}");
    }
    let mut extra = good.clone();
    extra.push(0);
    assert_eq!(Frame::decode(&extra), Err(Error::Length));
    let mut big = good.clone();
    big[8..12].copy_from_slice(&9000u32.to_le_bytes());
    assert_eq!(Frame::decode(&big), Err(Error::Bounds));
    let mut outside = good.clone();
    outside[20..24].copy_from_slice(&99u32.to_le_bytes()); // first tile x = 99 with w = 64
    assert_eq!(Frame::decode(&outside), Err(Error::Bounds));
    let mut many = good.clone();
    many[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(Frame::decode(&many), Err(Error::Length));
    assert!(Tracker::new(100, 70).frame(&px[..10], 100).is_none());
}
