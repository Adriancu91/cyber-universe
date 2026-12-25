//! Rădăcina pătrată fără `std`, rotunjită corect (cea mai apropiată valoare `f64`, la egalitate cifra pară), ca
//! `math.sqrt` din Python (IEEE 754 cere rotunjire corectă la rădăcină). Calculul e pe întregi: rădăcina întreagă a
//! mantisei mutate, apoi rotunjirea cu bitul de gardă și restul.

/// Rădăcina întreagă (partea întreagă a lui √n), cifră cu cifră în baza 4.
fn isqrt(mut n: u128) -> u128 {
    let mut r: u128 = 0;
    let mut bit: u128 = 1u128 << 126;
    while bit > n {
        bit >>= 2;
    }
    while bit != 0 {
        if n >= r + bit {
            n -= r + bit;
            r = (r >> 1) + bit;
        } else {
            r >>= 1;
        }
        bit >>= 2;
    }
    r
}

/// `math.sqrt(x)`. Pentru x < 0 Python ridică `ValueError`; aici dă NaN (cine cheamă verifică înainte).
pub fn sqrt(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 || x.is_infinite() {
        return x;
    }
    let biti = x.to_bits();
    let exp_brut = ((biti >> 52) & 0x7ff) as i32;
    let frac = biti & ((1u64 << 52) - 1);
    let (mut m, mut e) = if exp_brut == 0 {
        (frac, -1074)
    } else {
        (frac | (1u64 << 52), exp_brut - 1075)
    };
    while m < (1u64 << 52) {
        m <<= 1;
        e -= 1;
    }
    // x = m · 2^e, m în [2^52, 2^53). N = m · 2^s cu e − s par; N în [2^110, 2^112) → √N în [2^55, 2^56).
    let s: i32 = if e % 2 == 0 { 58 } else { 59 };
    let n = (m as u128) << s;
    let r = isqrt(n);
    let exact = r * r == n;
    let mut q = (r >> 3) as u64; // 53 de biți
    let garda = (r >> 2) & 1 == 1;
    let rest = (r & 3) != 0 || !exact;
    let mut exp2 = (e - s) / 2 + 3; // √x = q · 2^exp2 (înainte de rotunjire)
    if garda && (rest || q & 1 == 1) {
        q += 1;
        if q == (1u64 << 53) {
            q >>= 1;
            exp2 += 1;
        }
    }
    // q în [2^52, 2^53): valoarea = q · 2^exp2 = 1.f · 2^(exp2 + 52); rezultatul e mereu un număr normal.
    let deplasat = (exp2 + 52 + 1023) as u64;
    f64::from_bits((deplasat << 52) | (q & ((1u64 << 52) - 1)))
}

#[cfg(test)]
mod teste {
    use super::sqrt;

    #[test]
    fn la_fel_ca_std() {
        // Un generator simplu (xorshift), valori din toate zonele: subnormale, mici, în jur de 1, mari.
        let mut st: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..200_000 {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            let x = f64::from_bits(st & 0x7fff_ffff_ffff_ffff);
            if !x.is_finite() {
                continue;
            }
            assert_eq!(sqrt(x).to_bits(), x.sqrt().to_bits(), "x = {:e}", x);
            let y = (st % 1_000_000) as f64 / 999_983.0;
            assert_eq!(sqrt(y).to_bits(), y.sqrt().to_bits(), "y = {:e}", y);
        }
        for k in 0..10_000u64 {
            let x = (k * k) as f64;
            assert_eq!(sqrt(x), k as f64);
        }
        assert!(sqrt(-1.0).is_nan());
        assert_eq!(
            sqrt(f64::MIN_POSITIVE / 4.0),
            (f64::MIN_POSITIVE / 4.0).sqrt()
        );
    }
}
