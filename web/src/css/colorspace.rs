//! The color spaces of CSS Color 4 (§9, §10): CIE Lab / LCH, OKLab / OKLCh and the predefined RGB and XYZ spaces of
//! `color()`, all converted to sRGB for painting (out-of-gamut values are clipped). The conversion matrices are the
//! ones the specification gives (from each space's primaries and white point); OKLab is Björn Ottosson's published
//! definition. no_std has no `pow`: `ln` / `exp` here are small series, precise to about 1e-12.

const LN2: f64 = core::f64::consts::LN_2;

/// Natural logarithm of x > 0.
fn ln(x: f64) -> f64 {
    if x <= 0.0 {
        return f64::NEG_INFINITY;
    }
    // x = m · 2^e with m in [1, 2).
    let bits = x.to_bits();
    let e = ((bits >> 52) & 0x7FF) as i64 - 1023;
    let m = f64::from_bits((bits & 0x000F_FFFF_FFFF_FFFF) | 0x3FF0_0000_0000_0000);
    // ln m = 2 atanh(t), t = (m - 1) / (m + 1), |t| < 1/3.
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let (mut sum, mut p) = (0.0, t);
    let mut k = 1.0;
    while k < 60.0 {
        sum += p / k;
        p *= t2;
        k += 2.0;
    }
    2.0 * sum + e as f64 * LN2
}

fn exp(x: f64) -> f64 {
    if x > 709.0 {
        return f64::INFINITY;
    }
    if x < -745.0 {
        return 0.0;
    }
    // x = k ln 2 + r, |r| <= ln 2 / 2.
    let k = (x / LN2 + if x >= 0.0 { 0.5 } else { -0.5 }) as i64;
    let r = x - k as f64 * LN2;
    let (mut sum, mut term) = (1.0, 1.0);
    for n in 1..30 {
        term *= r / n as f64;
        sum += term;
    }
    sum * f64::from_bits(((k + 1023) as u64) << 52)
}

/// x^y for x >= 0.
fn pow(x: f64, y: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    exp(y * ln(x))
}

/// The sign of `c` applied to f(|c|): the transfer functions are odd.
fn odd(c: f64, f: impl Fn(f64) -> f64) -> f64 {
    if c < 0.0 { -f(-c) } else { f(c) }
}

fn mul(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

const D50_TO_D65: [[f64; 3]; 3] = [
    [0.955473421488075, -0.02309845494876471, 0.06325924320057072],
    [-0.0283697093338637, 1.0099953980813041, 0.021041441191917323],
    [0.012314014864481998, -0.020507649298898964, 1.330365926242124],
];

const XYZ_TO_LIN_SRGB: [[f64; 3]; 3] = [
    [3.2409699419045226, -1.537383177570094, -0.4986107602930034],
    [-0.9692436362808796, 1.8759675015077202, 0.04155505740717559],
    [0.05563007969699366, -0.20397695888897652, 1.0569715142428786],
];

const LIN_SRGB_TO_XYZ: [[f64; 3]; 3] = [
    [0.41239079926595934, 0.357584339383878, 0.1804807884018343],
    [0.21263900587151027, 0.715168678767756, 0.07219231536073371],
    [0.01933081871559182, 0.11919477979462598, 0.9505321522496607],
];

const P3_TO_XYZ: [[f64; 3]; 3] = [
    [0.4865709486482162, 0.26566769316909306, 0.1982172852343625],
    [0.2289745640697488, 0.6917385218365064, 0.079286914093745],
    [0.0, 0.04511338185890264, 1.043944368900976],
];

const A98_TO_XYZ: [[f64; 3]; 3] = [
    [0.5766690429101305, 0.1855582379065463, 0.1882286462349947],
    [0.29734497525053605, 0.6273635662554661, 0.07529145849399788],
    [0.02703136138641234, 0.07068885253582723, 0.9913375368376388],
];

/// To XYZ with the D50 white point.
const PROPHOTO_TO_XYZ_D50: [[f64; 3]; 3] = [
    [0.7977666449006423, 0.13518129740053308, 0.0313477341283922],
    [0.2880748288194013, 0.711835234241873, 0.00008993693872564],
    [0.0, 0.0, 0.8251046025104602],
];

const REC2020_TO_XYZ: [[f64; 3]; 3] = [
    [0.6369580483012914, 0.14461690358620832, 0.1688809751641721],
    [0.2627002120112671, 0.6779980715188708, 0.05930171646986196],
    [0.0, 0.028072693049087428, 1.060985057710791],
];

/// sRGB's transfer function, linear to encoded.
fn srgb_encode(c: f64) -> f64 {
    odd(c, |c| if c > 0.0031308 { 1.055 * pow(c, 1.0 / 2.4) - 0.055 } else { 12.92 * c })
}

/// Encoded to linear (sRGB and Display P3 share it).
fn srgb_decode(c: f64) -> f64 {
    odd(c, |c| if c <= 0.04045 { c / 12.92 } else { pow((c + 0.055) / 1.055, 2.4) })
}

/// XYZ (D65) to sRGB channels 0..=1, clipped.
fn xyz_to_srgb(xyz: [f64; 3]) -> [f64; 3] {
    mul(&XYZ_TO_LIN_SRGB, xyz).map(|c| srgb_encode(c).clamp(0.0, 1.0))
}

/// CIE Lab (D50; L 0..100) to sRGB 0..=1.
pub fn lab(l: f64, a: f64, b: f64) -> [f64; 3] {
    const K: f64 = 24389.0 / 27.0;
    const E: f64 = 216.0 / 24389.0;
    let f1 = (l + 16.0) / 116.0;
    let f0 = a / 500.0 + f1;
    let f2 = f1 - b / 200.0;
    let x = if f0 * f0 * f0 > E { f0 * f0 * f0 } else { (116.0 * f0 - 16.0) / K };
    let y = if l > K * E { f1 * f1 * f1 } else { l / K };
    let z = if f2 * f2 * f2 > E { f2 * f2 * f2 } else { (116.0 * f2 - 16.0) / K };
    let white = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];
    xyz_to_srgb(mul(&D50_TO_D65, [x * white[0], y * white[1], z * white[2]]))
}

/// OKLab (L 0..1) to sRGB 0..=1.
pub fn oklab(l: f64, a: f64, b: f64) -> [f64; 3] {
    let l_ = l + 0.3963377774 * a + 0.2158037573 * b;
    let m_ = l - 0.1055613458 * a - 0.0638541728 * b;
    let s_ = l - 0.0894841775 * a - 1.2914855480 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let lin = [
        4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
        -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
        -0.0041960863 * l3 - 0.7034186147 * m3 + 1.7076147010 * s3,
    ];
    lin.map(|c| srgb_encode(c).clamp(0.0, 1.0))
}

/// Polar (chroma, hue in degrees) to rectangular (a, b).
pub fn polar(c: f64, h: f64) -> (f64, f64) {
    let (s, co) = super::calc::sin_cos((h * core::f64::consts::PI / 180.0) as f32);
    (c * co as f64, c * s as f64)
}

/// A `color()` space's channels to sRGB 0..=1; None for a space we do not know.
pub fn predefined(space: &str, v: [f64; 3]) -> Option<[f64; 3]> {
    Some(match space {
        "srgb" => v.map(|c| c.clamp(0.0, 1.0)),
        "srgb-linear" => v.map(|c| srgb_encode(c).clamp(0.0, 1.0)),
        "display-p3" => xyz_to_srgb(mul(&P3_TO_XYZ, v.map(srgb_decode))),
        "display-p3-linear" => xyz_to_srgb(mul(&P3_TO_XYZ, v)),
        "a98-rgb" => xyz_to_srgb(mul(&A98_TO_XYZ, v.map(|c| odd(c, |c| pow(c, 563.0 / 256.0))))),
        "prophoto-rgb" => {
            let lin = v.map(|c| odd(c, |c| if c <= 16.0 / 512.0 { c / 16.0 } else { pow(c, 1.8) }));
            xyz_to_srgb(mul(&D50_TO_D65, mul(&PROPHOTO_TO_XYZ_D50, lin)))
        }
        "rec2020" => {
            const A: f64 = 1.09929682680944;
            const B: f64 = 0.018053968510807;
            let lin = v.map(|c| odd(c, |c| if c < B * 4.5 { c / 4.5 } else { pow((c + A - 1.0) / A, 1.0 / 0.45) }));
            xyz_to_srgb(mul(&REC2020_TO_XYZ, lin))
        }
        "xyz" | "xyz-d65" => xyz_to_srgb(v),
        "xyz-d50" => xyz_to_srgb(mul(&D50_TO_D65, v)),
        _ => return None,
    })
}

/// sRGB 0..=1 to linear-light XYZ (D65): for tests of the round trip.
pub fn srgb_to_xyz(v: [f64; 3]) -> [f64; 3] {
    mul(&LIN_SRGB_TO_XYZ, v.map(srgb_decode))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math() {
        assert!((ln(10.0) - core::f64::consts::LN_10).abs() < 1e-12);
        assert!((exp(1.0) - core::f64::consts::E).abs() < 1e-12);
        assert!((pow(2.0, 0.5) - core::f64::consts::SQRT_2).abs() < 1e-12);
    }

    #[test]
    fn known_colors() {
        let px = |v: [f64; 3]| v.map(|c| (c * 255.0 + 0.5) as u8);
        // CSS Color 4's examples: green as Lab / OKLCh, white and black.
        assert_eq!(px(lab(46.2775, -47.5621, 48.5837)), [0, 128, 0]);
        let (a, b) = polar(0.17686, 142.4953);
        assert_eq!(px(oklab(0.519752, a, b)), [0, 128, 0]);
        assert_eq!(px(lab(100.0, 0.0, 0.0)), [255, 255, 255]);
        assert_eq!(px(predefined("display-p3", [1.0, 1.0, 1.0]).unwrap()), [255, 255, 255]);
        let xyz = srgb_to_xyz([0.0, 128.0 / 255.0, 0.0]);
        assert_eq!(px(predefined("xyz", xyz).unwrap()), [0, 128, 0]);
    }
}
