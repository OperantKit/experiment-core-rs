//! The natural logarithm.

/// The logarithm of `x`, for `x` above 0 and at most 1.
///
/// On wasm32 it is the double nearest to the true value. The `f64::ln` there
/// misses that one often enough to change the last digit of some time in more
/// than a third of random sessions; that of macOS, which the command and Python use,
/// misses it about seven times in ten thousand.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn ln(x: f64) -> f64 {
    x.ln()
}

#[cfg(target_arch = "wasm32")]
pub(crate) use nearest::ln;

#[cfg(any(test, target_arch = "wasm32"))]
mod nearest {
    //! Double-double arithmetic: a value is the sum of the two numbers, about
    //! 106 bits.

    type Pair = (f64, f64);

    /// ln 2.
    const LN_2: Pair = (std::f64::consts::LN_2, 2.319_046_813_846_299_6e-17);

    /// Terms of the series for the logarithm of the mantissa. The argument is
    /// at most 0.1716, so the first term left out is below 2^-110.
    const TERMS: u32 = 24;

    /// The logarithm of a normal `x` above 0.
    pub(crate) fn ln(x: f64) -> f64 {
        // x = m * 2^k with m from 0.707 to 1.414.
        let bits = x.to_bits();
        let mut k = (bits >> 52) as i32 - 1023;
        let mut m = f64::from_bits((bits & ((1 << 52) - 1)) | (1023 << 52));
        if m > std::f64::consts::SQRT_2 {
            m *= 0.5;
            k += 1;
        }
        // ln m = 2 (s + s^3 / 3 + s^5 / 5 + ...)
        let s = div(sum(m, -1.0), sum(m, 1.0));
        let square = mul(s, s);
        let mut series = (0.0, 0.0);
        for n in (0..TERMS).rev() {
            let term = div((1.0, 0.0), (f64::from(2 * n + 1), 0.0));
            series = add(mul(series, square), term);
        }
        let mantissa = mul(mul((2.0, 0.0), s), series);
        let total = add(mul((f64::from(k), 0.0), LN_2), mantissa);
        total.0 + total.1
    }

    /// The exact sum.
    fn sum(a: f64, b: f64) -> Pair {
        let s = a + b;
        let t = s - a;
        (s, (a - (s - t)) + (b - t))
    }

    /// The exact sum for `|a| >= |b|`.
    fn quick_sum(a: f64, b: f64) -> Pair {
        let s = a + b;
        (s, b - (s - a))
    }

    /// The exact product (Dekker; wasm32 has no fused multiply-add).
    fn product(a: f64, b: f64) -> Pair {
        let split = |x: f64| {
            let c = 134_217_729.0 * x;
            let high = c - (c - x);
            (high, x - high)
        };
        let p = a * b;
        let ((ah, al), (bh, bl)) = (split(a), split(b));
        (p, ((ah * bh - p) + ah * bl + al * bh) + al * bl)
    }

    fn add(a: Pair, b: Pair) -> Pair {
        let (s, e) = sum(a.0, b.0);
        let (t, f) = sum(a.1, b.1);
        let (s, e) = quick_sum(s, e + t);
        quick_sum(s, e + f)
    }

    fn mul(a: Pair, b: Pair) -> Pair {
        let (p, e) = product(a.0, b.0);
        quick_sum(p, e + (a.0 * b.1 + a.1 * b.0))
    }

    fn div(a: Pair, b: Pair) -> Pair {
        let q1 = a.0 / b.0;
        let r = add(a, mul((-q1, 0.0), b));
        let q2 = r.0 / b.0;
        let r = add(r, mul((-q2, 0.0), b));
        add(quick_sum(q1, q2), (r.0 / b.0, 0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::nearest::ln;

    /// The bits of an argument and of the double nearest to its logarithm,
    /// computed with 60 decimal digits.
    const CASES: [(u64, u64); 40] = [
        (0x3fefffffffffffff, 0xbca0000000000000),
        (0x3feffffffffffffe, 0xbcb0000000000001),
        (0x3fe0000000000000, 0xbfe62e42fefa39ef),
        (0x3fe6a09e667f3bcc, 0xbfd62e42fefa39f1),
        (0x3fe6a09e667f3bcd, 0xbfd62e42fefa39ee),
        (0x3fe6a09e667f3bce, 0xbfd62e42fefa39eb),
        (0x3ca0000000000000, 0xc0425e4f7b2737fa),
        (0x3cb8000000000000, 0xc041d1b02751cfe2),
        (0x3fb999999999999a, 0xc0026bb1bbb55515),
        (0x3feccccccccccccd, 0xbfbaf8e8210a415c),
        (0x3feffffde7210be9, 0xbeb0c6f82d74d230),
        (0x3fd82260edf4d940, 0xbfef353e2a4ded25),
        (0x3fd0868fdd21b824, 0xbff5a9dce0dea0b6),
        (0x3fca3718e4f3ee04, 0xbff95efc71ae7272),
        (0x3fad77280a24af40, 0xc006d741da8eba8e),
        (0x3fd0a58072c8a39c, 0xbff58c0421782c95),
        (0x3fb3e2824f09e9e0, 0xc00471181df3940f),
        (0x3fef1263a0a37bc9, 0xbf9e23ff65ff707b),
        (0x3fe1199e84e56b1f, 0xbfe40d8ab25f1130),
        (0x3fad0059300f8580, 0xc006f7c5578afb0c),
        (0x3fd677336f95cdf8, 0xbff0c0169b751534),
        (0x3fb95e95dafb12f0, 0xc0027e3849ed5ef6),
        (0x3fec609de283489b, 0xbfbec1a921a0afbd),
        (0x3fe0fd62e886b63c, 0xbfe4428bcb4f382a),
        (0x3fe81c134a7a1a99, 0xbfd21eaf9d8d8b92),
        (0x3fdd3305a72f280c, 0xbfe91c933bed23c8),
        (0x3fdb448c2e015ee6, 0xbfeb4d3bb59cdb22),
        (0x3fef94918d134494, 0xbf8b0918275ec793),
        (0x3fe9108caa5e0da7, 0xbfcf447cb1e1a974),
        (0x3fe70e7aff458df6, 0xbfd4fa6f91aa93ef),
        (0x3fb56a63c43dc670, 0xc003d9353643b1ca),
        (0x3fcdfcb559c4dd64, 0xbff7385e0cb6af21),
        (0x3feae485b4f3c9d3, 0xbfc641c6a3ebb347),
        (0x3fc9f7165ed95e1c, 0xbff9863dabd0ab9c),
        (0x3feb8f37a1873e5c, 0xbfc31f3bdd808016),
        (0x3fd87ba86c70f9fe, 0xbfeebfb69b9f3351),
        (0x3febf214737895db, 0xbfc15740db36557f),
        (0x3feff175d81c539e, 0xbf5d1aecffb04319),
        (0x3fc075cf2fea3cc8, 0xc000689f715d9164),
        (0x3fe94c2220e7d70e, 0xbfce159bd71a4ecc),
    ];

    #[test]
    fn is_the_nearest_double() {
        for (x, want) in CASES {
            let got = ln(f64::from_bits(x));
            assert_eq!(got.to_bits(), want, "ln({:?})", f64::from_bits(x));
        }
        assert_eq!(ln(1.0).to_bits(), 0.0_f64.to_bits());
    }

    /// Within one unit in the last place of the platform's logarithm.
    #[test]
    fn is_next_to_the_logarithm_of_the_platform() {
        for i in 1..=100_000_u32 {
            let x = f64::from(i) / 100_000.0;
            let (a, b) = (ln(x).to_bits(), x.ln().to_bits());
            assert!(a.abs_diff(b) <= 1, "ln({x})");
        }
    }
}
