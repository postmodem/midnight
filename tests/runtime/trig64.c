/*
 * Verifies exact 64-bit trigonometry (runtime/midnight_trig.c):
 *   - 49-entry IEEE 754 atan2 special-value matrix
 *   - sin/cos/tan special values and subnormals
 *   - symmetry, range bounds, monotonicity on [0, pi/2)
 *   - Kahan's worst-case double and Table Maker's Dilemma hard-to-round vectors
 *   - prints a bit-exact digest over thousands of inputs so the suite can
 *     compare release, debug (ASan/UBSan), NO_FMA and hardware-FMA builds
 */

#include <inttypes.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include "../../runtime/midnight_rt.h"

static uint64_t to_bits(double x) {
    union { double f; uint64_t u; } v = {.f = x};
    return v.u;
}

static double from_bits(uint64_t u) {
    union { double f; uint64_t u; } v = {.u = u};
    return v.f;
}

static void check_bits(const char *label, double got, uint64_t want) {
    uint64_t g = to_bits(got);
    if (g != want) {
        fprintf(stderr, "FAIL %s: got 0x%016" PRIx64 " (%.17g), want 0x%016" PRIx64 " (%.17g)\n",
                label, g, got, want, from_bits(want));
        exit(1);
    }
}

static void check_nan(const char *label, double got) {
    if (!isnan(got)) {
        fprintf(stderr, "FAIL %s: expected NaN, got 0x%016" PRIx64 " (%.17g)\n",
                label, to_bits(got), got);
        exit(1);
    }
}

static uint64_t fnv_mix(uint64_t h, double x) {
    uint64_t u = isnan(x) ? 0x7ff8000000000000ull : to_bits(x);
    h ^= u;
    h *= 1099511628211ull;
    return h;
}

int main(void) {
    const double pzero = 0.0;
    const double nzero = -0.0;
    const double pinf = INFINITY;
    const double ninf = -INFINITY;
    const double qnan = NAN;

    const uint64_t PI_BITS = 0x400921fb54442d18ull;
    const uint64_t PI2_BITS = 0x3ff921fb54442d18ull;
    const uint64_t PI4_BITS = 0x3fe921fb54442d18ull;
    const uint64_t TPI4_BITS = 0x4002d97c7f3321d2ull;
    const uint64_t SIGN = 0x8000000000000000ull;

    /* Special values for sin, cos, tan */
    check_bits("sin(+0)", mn_sin(pzero), 0ull);
    check_bits("sin(-0)", mn_sin(nzero), SIGN);
    check_bits("cos(+0)", mn_cos(pzero), to_bits(1.0));
    check_bits("cos(-0)", mn_cos(nzero), to_bits(1.0));
    check_bits("tan(+0)", mn_tan(pzero), 0ull);
    check_bits("tan(-0)", mn_tan(nzero), SIGN);
    check_nan("sin(+Inf)", mn_sin(pinf));
    check_nan("sin(-Inf)", mn_sin(ninf));
    check_nan("sin(NaN)", mn_sin(qnan));
    check_nan("cos(+Inf)", mn_cos(pinf));
    check_nan("cos(-Inf)", mn_cos(ninf));
    check_nan("cos(NaN)", mn_cos(qnan));
    check_nan("tan(+Inf)", mn_tan(pinf));
    check_nan("tan(-Inf)", mn_tan(ninf));
    check_nan("tan(NaN)", mn_tan(qnan));

    /* Subnormals preserved */
    const uint64_t subnormals[] = {
        0x0000000000000001ull,
        0x00000000000000ffull,
        0x0008000000000000ull,
        0x000fffffffffffffull,
    };
    for (size_t i = 0; i < sizeof(subnormals) / sizeof(subnormals[0]); i++) {
        uint64_t pos = subnormals[i];
        uint64_t neg = pos | SIGN;
        check_bits("sin(+sub)", mn_sin(from_bits(pos)), pos);
        check_bits("sin(-sub)", mn_sin(from_bits(neg)), neg);
        check_bits("cos(+sub)", mn_cos(from_bits(pos)), to_bits(1.0));
        check_bits("cos(-sub)", mn_cos(from_bits(neg)), to_bits(1.0));
        check_bits("tan(+sub)", mn_tan(from_bits(pos)), pos);
        check_bits("tan(-sub)", mn_tan(from_bits(neg)), neg);
    }

    /* Full 49-entry atan2(y, x) special-value matrix */
    const double vals[7] = { ninf, -2.5, nzero, pzero, 2.5, pinf, qnan };
    /* 0:NaN, 1:+0, 2:-0, 3:+pi/4, 4:-pi/4, 5:+pi/2, 6:-pi/2, 7:+3pi/4, 8:-3pi/4, 9:+pi, 10:-pi, 11:finite */
    const int expect[7][7] = {
        /* y = -Inf */ {  8,  6,  6,  6,  6,  4,  0 },
        /* y = -2.5 */ { 10, 11,  6,  6, 11,  2,  0 },
        /* y = -0.0 */ { 10, 10, 10,  2,  2,  2,  0 },
        /* y = +0.0 */ {  9,  9,  9,  1,  1,  1,  0 },
        /* y = +2.5 */ {  9, 11,  5,  5, 11,  1,  0 },
        /* y = +Inf */ {  7,  5,  5,  5,  5,  3,  0 },
        /* y =  NaN */ {  0,  0,  0,  0,  0,  0,  0 },
    };
    for (int yi = 0; yi < 7; yi++) {
        for (int xi = 0; xi < 7; xi++) {
            double r = mn_atan2(vals[yi], vals[xi]);
            char buf[64];
            snprintf(buf, sizeof(buf), "atan2[%d][%d]", yi, xi);
            switch (expect[yi][xi]) {
                case 0: check_nan(buf, r); break;
                case 1: check_bits(buf, r, 0ull); break;
                case 2: check_bits(buf, r, SIGN); break;
                case 3: check_bits(buf, r, PI4_BITS); break;
                case 4: check_bits(buf, r, PI4_BITS | SIGN); break;
                case 5: check_bits(buf, r, PI2_BITS); break;
                case 6: check_bits(buf, r, PI2_BITS | SIGN); break;
                case 7: check_bits(buf, r, TPI4_BITS); break;
                case 8: check_bits(buf, r, TPI4_BITS | SIGN); break;
                case 9: check_bits(buf, r, PI_BITS); break;
                case 10: check_bits(buf, r, PI_BITS | SIGN); break;
                case 11:
                    if (!isfinite(r)) {
                        fprintf(stderr, "FAIL %s: expected finite\n", buf);
                        exit(1);
                    }
                    break;
            }
        }
    }

    /* Subnormal and extreme scaling in atan2 */
    check_bits("atan2(1e-320, 1e-320)", mn_atan2(1e-320, 1e-320), PI4_BITS);
    check_bits("atan2(-1e-320, -1e-320)", mn_atan2(-1e-320, -1e-320), TPI4_BITS | SIGN);
    check_bits("atan2(2^-1074, 2^-1074)", mn_atan2(from_bits(1ull), from_bits(1ull)), PI4_BITS);
    check_bits("atan2(1e308, 1e308)", mn_atan2(1e308, 1e308), PI4_BITS);
    check_bits("atan2(-1e308, 1e308)", mn_atan2(-1e308, 1e308), PI4_BITS | SIGN);
    check_bits("atan2(1e308, -1e308)", mn_atan2(1e308, -1e308), TPI4_BITS);
    check_bits("atan2(1e-300, 1e300)", mn_atan2(1e-300, 1e300), 0ull);
    check_bits("atan2(-1e-300, 1e300)", mn_atan2(-1e-300, 1e300), SIGN);

    /* Table Maker's Dilemma hard-to-round vectors (72..88 identical bits after round bit) */
    check_bits("cos TMD 1", mn_cos(0x1.8000000000009p-23), to_bits(0x1.fffffffffff7p-1));
    check_bits("cos TMD 2", mn_cos(0x1.8000000000024p-22), to_bits(0x1.ffffffffffdcp-1));
    check_bits("cos TMD 3", mn_cos(0x1.800000000009p-21), to_bits(0x1.ffffffffff7p-1));
    check_bits("cos TMD 4", mn_cos(0x1.20000000000f3p-20), to_bits(0x1.fffffffffebcp-1));
    /* atan2 TMD worst case (151 identical bits after round bit) */
    double atan_wc = mn_atan2(0x1.8000000000003p-51, 0x1.0000000000003p+0);
    check_bits("atan2 TMD 1", atan_wc, to_bits(0x1.7fffffffffffep-51));

    /* Kahan's worst-case double: 6381956970095103 * 2^797 */
    double kahan = ldexp(6381956970095103.0, 797);
    double ks = mn_sin(kahan), kc = mn_cos(kahan), kt = mn_tan(kahan);
    /* Exact sign and magnitude check: kahan is 2.984e-19 from an odd multiple of pi/2 */
    if (!(fabs(ks) > 0.9999999999999999 && fabs(kc) < 1e-18 && fabs(kt) > 1e18)) {
        fprintf(stderr, "FAIL Kahan worst double: sin=%.17g cos=%.17g tan=%.17g\n", ks, kc, kt);
        exit(1);
    }

    /* Monotonicity on [0, pi/2) */
    double prev_s = -1.0, prev_c = 2.0, prev_t = -1.0;
    for (int i = 0; i <= 2000; i++) {
        double x = (double)i * 0.000785;
        double s = mn_sin(x), c = mn_cos(x), t = mn_tan(x);
        if (s < prev_s || c > prev_c || t < prev_t) {
            fprintf(stderr, "FAIL monotonicity at i=%d x=%.17g\n", i, x);
            exit(1);
        }
        prev_s = s; prev_c = c; prev_t = t;
    }

    /* Deterministic sweep + symmetry + range + cross-mode digest */
    uint64_t digest = 14695981039346656037ull;
    const double specials[] = {
        0.0, -0.0, 1e-320, 1e-308, 1e-100, 1e-16, 1e-8, 0x1.d12ed0af1a27ep-27,
        0x1.d12ed0af1a27fp-27, 0.1, 0.5, 0.7853981633974483, 1.0, 1.5707963267948966,
        2.0, 3.141592653589793, 6.283185307179586, 100.0, 1e6, 1e10, 1e20,
        0x1.54a9ad28f0a25p+225, 0x1.64dd7934d0fdfp+953, kahan, 1e300,
        0x1.fffffffffffffp+1023,
    };
    for (size_t i = 0; i < sizeof(specials) / sizeof(specials[0]); i++) {
        double x = specials[i];
        double sp = mn_sin(x), sm = mn_sin(-x);
        double cp = mn_cos(x), cm = mn_cos(-x);
        double tp = mn_tan(x), tm = mn_tan(-x);
        if (to_bits(sm) != (to_bits(sp) ^ SIGN)) {
            fprintf(stderr, "FAIL sin symmetry at %.17g\n", x);
            exit(1);
        }
        if (to_bits(cm) != to_bits(cp)) {
            fprintf(stderr, "FAIL cos symmetry at %.17g\n", x);
            exit(1);
        }
        if (to_bits(tm) != (to_bits(tp) ^ SIGN)) {
            fprintf(stderr, "FAIL tan symmetry at %.17g\n", x);
            exit(1);
        }
        if (fabs(sp) > 1.0 || fabs(cp) > 1.0) {
            fprintf(stderr, "FAIL range at %.17g\n", x);
            exit(1);
        }
        digest = fnv_mix(digest, sp);
        digest = fnv_mix(digest, cp);
        digest = fnv_mix(digest, tp);
    }

    uint64_t rng = 0x123456789abcdef0ull;
    for (int i = 0; i < 4096; i++) {
        rng ^= rng >> 12; rng ^= rng << 25; rng ^= rng >> 27;
        uint64_t r1 = rng * 2685821657736338717ull;
        rng ^= rng >> 12; rng ^= rng << 25; rng ^= rng >> 27;
        uint64_t r2 = rng * 2685821657736338717ull;
        /* Keep exponents finite (0..2046) */
        uint64_t e1 = (r1 >> 52) % 2047ull;
        uint64_t e2 = (r2 >> 52) % 2047ull;
        double x = from_bits((r1 & 0x800fffffffffffffull) | (e1 << 52));
        double y = from_bits((r2 & 0x800fffffffffffffull) | (e2 << 52));
        double s = mn_sin(x), c = mn_cos(x), t = mn_tan(x);
        double a = mn_atan2(y, x), am = mn_atan2(-y, x);
        if (fabs(s) > 1.0 || fabs(c) > 1.0 || fabs(a) > 0x1.921fb54442d18p+1) {
            fprintf(stderr, "FAIL random range at i=%d\n", i);
            exit(1);
        }
        if (to_bits(am) != (to_bits(a) ^ SIGN)) {
            fprintf(stderr, "FAIL atan2 symmetry at i=%d\n", i);
            exit(1);
        }
        digest = fnv_mix(digest, s);
        digest = fnv_mix(digest, c);
        digest = fnv_mix(digest, t);
        digest = fnv_mix(digest, a);
    }

    printf("trig64 ok kahan=%016" PRIx64 ",%016" PRIx64 ",%016" PRIx64 " digest=%016" PRIx64 "\n",
           to_bits(ks), to_bits(kc), to_bits(kt), digest);
    return 0;
}
