# Trigonometry

This document defines `Math.sin`, `Math.cos`, `Math.tan` and `Math.atan2` in
Midnight, in both 64-bit ordinary code and 32-bit GPU and drawing code. It is
part of the [language reference](language.md).

## Ordinary code (64-bit `Float`)

In ordinary code — top-level statements, constants, resource defaults,
functions, ordinary systems and independent loops on several cores —
`Math.sin(x)`, `Math.cos(x)`, `Math.tan(x)` and `Math.atan2(y, x)` return the
exact real mathematical value rounded to the nearest IEEE 754 binary64 `Float`,
ties to even (IEEE 754-2019 Clause 9.2).

Because every input has one mathematically defined rounded result, ordinary
64-bit trigonometry produces the exact same 64 bits on every operating system,
CPU architecture, FMA configuration, build mode and thread count, across the
entire finite `Float` domain ($|x| < 2^{1024}$).

### Special values, subnormals and identities (`Float`)

Subnormal values are preserved: for subnormal `x`, `Math.sin(x)` and
`Math.tan(x)` return `x` with its sign, and `Math.cos(x)` returns `1.0`.
`Math.atan2(y, x)` scales subnormal and huge inputs without spurious underflow
or overflow (for example, `Math.atan2(1e-320, 1e-320)` and
`Math.atan2(1e308, 1e308)` are both `Math::PI / 4`).

| `x` | `Math.sin(x)` | `Math.cos(x)` | `Math.tan(x)` |
| --- | ------------- | ------------- | ------------- |
| `+0.0` | `+0.0` | `+1.0` | `+0.0` |
| `-0.0` | `-0.0` | `+1.0` | `-0.0` |
| `+Infinity`, `-Infinity` | `NaN` | `NaN` | `NaN` |
| `NaN` | `NaN` | `NaN` | `NaN` |
| subnormal `x` | `x` | `+1.0` | `x` |

For every finite `x` and non-`NaN` `(y, x)`:

- Symmetry: `sin(-x) == -sin(x)`, `cos(-x) == cos(x)`, `tan(-x) == -tan(x)`,
  `atan2(-y, x) == -atan2(y, x)`.
- Range: `|sin(x)| <= 1.0`, `|cos(x)| <= 1.0`, `|atan2(y, x)| <= Math::PI`.
- Monotonicity: `sin` and `tan` are non-decreasing and `cos` is non-increasing
  on $[0, \pi / 2)$.

### `Math.atan2(y, x)` special-value matrix

This 49-entry matrix applies to both 64-bit ordinary `Math.atan2` and 32-bit
GPU `Math.atan2` (with $\pi$, $\pi/2$, $\pi/4$ and $3\pi/4$ rounded to the
format, and subnormals treated as signed zero in 32-bit GPU code):

| `y` \ `x` | `-Infinity` | finite `x < 0` | `-0.0` | `+0.0` | finite `x > 0` | `+Infinity` | `NaN` |
| --------- | ----------- | -------------- | ------ | ------ | -------------- | ----------- | ----- |
| `+Infinity` | `+3*pi/4` | `+pi/2` | `+pi/2` | `+pi/2` | `+pi/2` | `+pi/4` | `NaN` |
| finite `y > 0` | `+pi` | `(pi/2, pi)` | `+pi/2` | `+pi/2` | `(0, pi/2)` | `+0.0` | `NaN` |
| `+0.0` | `+pi` | `+pi` | `+pi` | `+0.0` | `+0.0` | `+0.0` | `NaN` |
| `-0.0` | `-pi` | `-pi` | `-pi` | `-0.0` | `-0.0` | `-0.0` | `NaN` |
| finite `y < 0` | `-pi` | `(-pi, -pi/2)` | `-pi/2` | `-pi/2` | `(-pi/2, 0)` | `-0.0` | `NaN` |
| `-Infinity` | `-3*pi/4` | `-pi/2` | `-pi/2` | `-pi/2` | `-pi/2` | `-pi/4` | `NaN` |
| `NaN` | `NaN` | `NaN` | `NaN` | `NaN` | `NaN` | `NaN` | `NaN` |

## GPU systems and rotated draws (32-bit `Float`)

In every `gpu system` and `strict gpu system` — including functions called from
one, whether run on the GPU or on the CPU — and in the vertex stage of rotated
`Draw.image` and `Draw.rect`, `Math.sin`, `Math.cos`, `Math.tan` and
`Math.atan2` are defined by the pure 32-bit integer algorithm below.

### Contract (`Float32`)

- **Pure 32-bit integer arithmetic:** every step uses only wrapping 32-bit
  integer operations (`u32` and `i32`). The algorithm uses no `f32` or `f64`
  arithmetic, no `u64` or `i64` arithmetic, no lookup arrays and no `mn_z` xor
  barriers. Inputs enter as raw IEEE 754 binary32 bit patterns (`u32`), and
  outputs leave as raw binary32 bit patterns (`u32`). Because every step is
  exact integer arithmetic, every input yields the exact same 32 bits on every
  GPU, driver, CPU, operating system and build mode, regardless of hardware
  FMA, shader reassociation or fast-math flags.
- **Subnormals treated as zero:** matching strict 32-bit arithmetic, any
  subnormal operand ($0 < |x| < 2^{-126}$, i.e., `(bits & 0x7f800000) == 0`) is
  treated as zero with its sign, and any result whose rounded magnitude is
  below $2^{-126}$ flushes to zero with its sign (flush after rounding).
- **Special values:**
  - `sin(±0.0) = ±0.0`, `cos(±0.0) = +1.0` (`0x3f800000`), `tan(±0.0) = ±0.0`.
    Subnormal inputs produce the same bits as signed zero (`sign` for `sin` and
    `tan`, `0x3f800000` for `cos`).
  - `sin(±Infinity) = NaN`, `cos(±Infinity) = NaN`, `tan(±Infinity) = NaN`;
    any `NaN` operand yields quiet `NaN` (`0x7fc00000`).
  - `atan2(y, x)` follows the 49-entry matrix above with binary32 constants
    (`PI_F32`, `PI_2_F32`, `PI_4_F32`, `TPI_4_F32`) and subnormal operands
    flushed to signed zero before classification.
- **Identities and monotonicity:** for every finite `x` and non-`NaN` `(y, x)`:
  - Symmetry: `sin(-x) == -sin(x)`, `cos(-x) == cos(x)`, `tan(-x) == -tan(x)`,
    `atan2(-y, x) == -atan2(y, x)`.
  - Range: `|sin(x)| <= 1.0`, `|cos(x)| <= 1.0`, `|atan2(y, x)| <= 0x40490fdb`.
  - Monotonicity: `sin` and `tan` are non-decreasing and `cos` is
    non-increasing across $[0, \pi / 2)$ (every binary32 bit pattern from
    `0x00000000` through `0x3fc90fda`).
  - Combined `u32_sincosf(x)` (used by rotated draws) returns the exact same
    bits as `(u32_sinf(x), u32_cosf(x))` for every 32-bit input.
- **Accuracy:** worst-case error against the exact real mathematical value over
  the entire finite `Float32` domain is at most **0.51 ULP** for `sin` and
  `cos`, and at most **0.53 ULP** for `tan` and `atan2`, with zero errors of
  2 ULP or more.

### Constants

All constants are exact 32-bit unsigned integers (`u32`).

#### Fractional words of $2 / \pi$ (224 bits, Q0.224)

Used for Payne-Hanek range reduction across the full finite binary32 exponent
range ($|x| < 2^{128}$):

| Name | Hex value | Bit slice of $2 / \pi$ |
| ---- | --------- | ---------------------- |
| `W0` | `0xa2f9836e` | bits 1..32 |
| `W1` | `0x4e441529` | bits 33..64 |
| `W2` | `0xfc2757d1` | bits 65..96 |
| `W3` | `0xf534ddc0` | bits 97..128 |
| `W4` | `0xdb629599` | bits 129..160 |
| `W5` | `0x3c439041` | bits 161..192 |
| `W6` | `0xfe5163ab` | bits 193..224 |

#### Minimax polynomial coefficients (Q1.31)

$S(u) = \sin\!\left(\frac{\pi}{2} t\right) / t$ on $u = t^2 \in [0, 0.25]$
(degree 4, alternating signs $+u^0 - u^1 + u^2 - u^3 + u^4$):

| Name | Hex value | Term |
| ---- | --------- | ---- |
| `S0` | `0xc90fdaa2` | $+u^0$ |
| `S1` | `0x52aef396` | $-u^1$ |
| `S2` | `0x0a335dd6` | $+u^2$ |
| `S3` | `0x0099654f` | $-u^3$ |
| `S4` | `0x00052f21` | $+u^4$ |

$C(u) = \cos\!\left(\frac{\pi}{2} t\right)$ on $u = t^2 \in [0, 0.25]$
(degree 5, alternating signs $+u^0 - u^1 + u^2 - u^3 + u^4 - u^5$):

| Name | Hex value | Term |
| ---- | --------- | ---- |
| `C0` | `0x80000000` | $+u^0$ |
| `C1` | `0x9de9e64e` | $-u^1$ |
| `C2` | `0x20783e0f` | $+u^2$ |
| `C3` | `0x02aba774` | $-u^3$ |
| `C4` | `0x001e1e7d` | $+u^4$ |
| `C5` | `0x0000d077` | $-u^5$ |

$\text{atan\_P}(u) = \arctan(w) / w$ on $u = w^2 \in [0, (2 - \sqrt{3})^2]$
(degree 5, alternating signs $+u^0 - u^1 + u^2 - u^3 + u^4 - u^5$):

| Name | Hex value | Term |
| ---- | --------- | ---- |
| `P0` | `0x80000000` | $+u^0$ |
| `P1` | `0x2aaaaaa1` | $-u^1$ |
| `P2` | `0x199993b5` | $+u^2$ |
| `P3` | `0x1247c321` | $-u^3$ |
| `P4` | `0x0e1324f1` | $+u^4$ |
| `P5` | `0x09bdc0b8` | $-u^5$ |

#### `atan2` fixed-point and `binary32` constants

| Name | Hex value | Meaning |
| ---- | --------- | ------- |
| `TAN_PI_12_Q32` | `0x4498517a` | $(2 - \sqrt{3}) \cdot 2^{32}$ |
| `SQRT3_Q31` | `0xddb3d743` | $\sqrt{3} \cdot 2^{31}$ |
| `SQRT3_Q30` | `0x6ed9eba1` | $\sqrt{3} \cdot 2^{30}$ |
| `PI_6_Q31` | `0x430548e1` | $(\pi / 6) \cdot 2^{31}$ |
| `PI_2_Q30` | `0x6487ed51` | $(\pi / 2) \cdot 2^{30}$ |
| `PI_Q30` | `0xc90fdaa2` | $\pi \cdot 2^{30}$ |
| `PI_F32` | `0x40490fdb` | $\pi$ in binary32 |
| `PI_2_F32` | `0x3fc90fdb` | $\pi / 2$ in binary32 |
| `PI_4_F32` | `0x3f490fdb` | $\pi / 4$ in binary32 |
| `TPI_4_F32` | `0x4016cbe4` | $3\pi / 4$ in binary32 |

### Algorithm specification

Throughout this section, `+`, `-`, `*`, `&`, `|`, `^`, `<<`, `>>` and `/` on
`u32` values are wrapping 32-bit unsigned operations; signed exponents use
32-bit two's-complement `i32`. Every shift count is guaranteed to lie in
`0..31`. `clz(x)` returns the count of leading zero bits of `x` (`32` when
`x == 0`).

#### `mul32x32(a, b) -> (hi, lo)`

Exact unsigned 32-by-32 to 64-bit product split into 16-bit limbs:

```text
a0 = a & 0xffff,   a1 = a >> 16
b0 = b & 0xffff,   b1 = b >> 16
p00 = a0 * b0
p01 = a0 * b1
p10 = a1 * b0
p11 = a1 * b1
mid = (p00 >> 16) + (p01 & 0xffff) + (p10 & 0xffff)
lo  = (p00 & 0xffff) | (mid << 16)
hi  = p11 + (p01 >> 16) + (p10 >> 16) + (mid >> 16)
return (hi, lo)
```

#### `mulhi_u32(a, b) -> u32`

Rounded high 32 bits of `a * b`:

```text
(hi, lo) = mul32x32(a, b)
return hi + (lo >> 31)
```

#### `div64_32_norm(n_hi, n_lo, b) -> (q, rem)`

Exact 64-by-32 unsigned division $(n_{\text{hi}} \cdot 2^{32} + n_{\text{lo}}) / b$,
returning quotient `q` and remainder `rem`.

**Preconditions:** `b >= 0x7fffffff` and `n_hi < b`. (All call sites satisfy
both: `div_norm_q32` passes normalized `b >= 0x80000000` with `n_hi < b`, and
`u32_atan2f`'s $\pi / 6$ branch passes `den_q30 >= 0x7fee32ff >= 0x7fffffff`
with `n_hi < den_q30`.)

```text
bh = b >> 16
q1 = (bh == 0xffff) ? (n_hi >> 16) : (n_hi / (bh + 1))
(p1_hi, p1_lo) = mul32x32(q1, b)
s1_hi  = (p1_hi << 16) | (p1_lo >> 16)
s1_lo  = p1_lo << 16
borrow = (n_lo < s1_lo) ? 1 : 0
r_lo   = n_lo - s1_lo
r_hi   = n_hi - s1_hi - borrow
b16_hi = b >> 16
b16_lo = b << 16
repeat 3 times:
    if r_hi > b16_hi || (r_hi == b16_hi && r_lo >= b16_lo):
        bw   = (r_lo < b16_lo) ? 1 : 0
        r_lo = r_lo - b16_lo
        r_hi = r_hi - b16_hi - bw
        q1   = q1 + 1

r_top = (r_hi << 16) | (r_lo >> 16)
q0    = (bh == 0xffff) ? (r_top >> 16) : (r_top / (bh + 1))
(p0_hi, p0_lo) = mul32x32(q0, b)
bw0  = (r_lo < p0_lo) ? 1 : 0
r_lo = r_lo - p0_lo
r_hi = r_hi - p0_hi - bw0
repeat 3 times:
    if r_hi > 0 || r_lo >= b:
        bw   = (r_lo < b) ? 1 : 0
        r_lo = r_lo - b
        r_hi = r_hi - bw
        q0   = q0 + 1

return ((q1 << 16) + q0, r_lo)
```

#### `div_norm_q32(a, b) -> (sig, rem, exp_adj)`

Normalized quotient of two normalized 32-bit significands (`a >= 0x80000000`,
`b >= 0x80000000`), representing $(a / b) = (\text{sig} \cdot 2^{-31}) \cdot 2^{\text{exp\_adj}}$
with $\text{sig} \in [2^{31}, 2^{32} - 1]$:

```text
if a >= b:
    (sig, rem) = div64_32_norm(a >> 1, a << 31, b)
    return (sig, rem, 0)
else:
    (sig, rem) = div64_32_norm(a, 0, b)
    return (sig, rem, -1)
```

#### `pack_f32_u32(sign, exp, sig, sticky) -> u32`

Rounds a normalized significand `sig` in $[2^{31}, 2^{32} - 1]$ representing
$(\text{sig} \cdot 2^{-31}) \cdot 2^{\text{exp}}$, with extra sticky bits
`sticky` and sign bit `sign` (`0` or `0x80000000`), to nearest binary32 (ties
to even) with flush-after-rounding to signed zero for subnormals:

```text
mant = sig >> 8
rem  = sig & 0xff
if rem > 0x80 || (rem == 0x80 && (sticky != 0 || (mant & 1) != 0)):
    mant = mant + 1
    if mant == 0x01000000:
        mant = 0x00800000
        exp  = exp + 1
bexp = exp + 127
if bexp >= 255:
    return sign | 0x7f800000
if bexp <= 0:
    return sign
return sign | (u32(bexp) << 23) | (mant & 0x007fffff)
```

#### `reduce_pio2_u32(ax) -> (q, t_neg, t_hi, t_sig, t_lo, t_exp)`

Payne-Hanek range reduction for finite normal `ax` (`0x39800000 <= ax < 0x7f800000`),
decomposing $|x| = (q + (-1)^{t_{\text{neg}}} |t|) \cdot (\pi / 2)$ with
$q \in \{0, 1, 2, 3\}$ and $|t| \le 0.5$:

1. Unpack exponent and 24-bit significand:
   ```text
   e = i32(ax >> 23) - 127
   m = (ax & 0x007fffff) | 0x00800000
   ```
2. Select four consecutive words `(w0, w1, w2, w3)` of `W0..W6` without array
   indexing, then align 96 bits `(c0, c1, c2)` starting at bit `B`:
   ```text
   B  = (e > 25) ? u32(e - 25) : 0
   wi = B >> 5                  // 0..3
   bi = B & 31
   w0 = (wi == 0) ? W0 : ((wi == 1) ? W1 : ((wi == 2) ? W2 : W3))
   w1 = (wi == 0) ? W1 : ((wi == 1) ? W2 : ((wi == 2) ? W3 : W4))
   w2 = (wi == 0) ? W2 : ((wi == 1) ? W3 : ((wi == 2) ? W4 : W5))
   w3 = (wi == 0) ? W3 : ((wi == 1) ? W4 : ((wi == 2) ? W5 : W6))
   if bi == 0:
       c0 = w0;  c1 = w1;  c2 = w2
   else:
       rbi = 32 - bi
       c0 = (w0 << bi) | (w1 >> rbi)
       c1 = (w1 << bi) | (w2 >> rbi)
       c2 = (w2 << bi) | (w3 >> rbi)
   ```
3. Multiply `m` by 96-bit `(c0, c1, c2)` and shift left by 2 bits:
   ```text
   (pr2_hi, pr2_lo) = mul32x32(m, c2)
   (pr1_hi, pr1_lo) = mul32x32(m, c1)
   (pr0_hi, pr0_lo) = mul32x32(m, c0)

   p0    = pr2_lo
   p1    = pr1_lo + pr2_hi
   cy1   = (p1 < pr1_lo) ? 1 : 0
   t_sum = pr0_lo + pr1_hi
   cy2a  = (t_sum < pr0_lo) ? 1 : 0
   p2    = t_sum + cy1
   cy2b  = (p2 < t_sum) ? 1 : 0
   p3    = pr0_hi + cy2a + cy2b

   v2 = (p3 << 2) | (p2 >> 30)
   v1 = (p2 << 2) | (p1 >> 30)
   v0 = (p1 << 2) | (p0 >> 30)
   ```
4. Extract quadrant `q` and 64-bit fractional part `(f_hi, f_lo)`:
   ```text
   if e >= 25:
       q = v2 & 3;  f_hi = v1;  f_lo = v0
   else:
       s = u32(25 - e)
       if s < 32:
           rs   = 32 - s
           q    = (v2 >> s) & 3
           f_hi = (v2 << rs) | (v1 >> s)
           f_lo = (v1 << rs) | (v0 >> s)
       else:
           s2 = s - 32
           q  = 0
           if s2 == 0:
               f_hi = v2;  f_lo = v1
           else:
               rs2  = 32 - s2
               f_hi = v2 >> s2
               f_lo = (v2 << rs2) | (v1 >> s2)
   ```
5. Fold $[0.5, 1)$ into $[-0.5, 0)$:
   ```text
   t_neg = 0;  hi = f_hi;  lo = f_lo
   if f_hi >= 0x80000000:
       q     = (q + 1) & 3
       t_neg = 1
       lo    = 0 - f_lo
       hi    = (0 - f_hi) - ((f_lo != 0) ? 1 : 0)
   ```
6. Compute rounded Q0.32 `t_hi` (for $u = t^2$) and normalized `(t_sig, t_lo, t_exp)`
   representing $|t| = (t_{\text{sig}} \cdot 2^{-31}) \cdot 2^{t_{\text{exp}}}$:
   ```text
   t_hi = hi + (lo >> 31)
   if hi != 0:
       lz = clz(hi)
       if lz == 0:
           t_sig = hi;  t_lo = lo
       else:
           t_sig = (hi << lz) | (lo >> (32 - lz))
           t_lo  = lo << lz
       t_exp = -i32(lz) - 1
   else if lo != 0:
       lz    = clz(lo)
       t_sig = lo << lz
       t_lo  = 0
       t_exp = -i32(lz) - 33
   else:
       t_sig = 0;  t_lo = 0;  t_exp = -127
   return (q, t_neg, t_hi, t_sig, t_lo, t_exp)
   ```

#### Polynomial evaluators

Each evaluates an alternating-sign Horner polynomial in Q1.31 using `mulhi_u32`:

- **`eval_S_minimax(u) -> u32`:**
  ```text
  p = S4
  p = S3 - mulhi_u32(p, u)
  p = S2 - mulhi_u32(p, u)
  p = S1 - mulhi_u32(p, u)
  p = S0 - mulhi_u32(p, u)
  return p
  ```
- **`eval_C_minimax(u) -> u32`:**
  ```text
  p = C5
  p = C4 - mulhi_u32(p, u)
  p = C3 - mulhi_u32(p, u)
  p = C2 - mulhi_u32(p, u)
  p = C1 - mulhi_u32(p, u)
  p = C0 - mulhi_u32(p, u)
  return p
  ```
- **`eval_atan_P(u) -> u32`:**
  ```text
  p = P5
  p = P4 - mulhi_u32(p, u)
  p = P3 - mulhi_u32(p, u)
  p = P2 - mulhi_u32(p, u)
  p = P1 - mulhi_u32(p, u)
  p = P0 - mulhi_u32(p, u)
  return p
  ```

#### Packing helpers `pack_ts` and `pack_c`

- **`pack_ts(sign, t_sig, t_exp, S_q31) -> u32`:**
  ```text
  if t_sig == 0:
      return sign
  (p_hi, p_lo) = mul32x32(t_sig, S_q31)
  if p_hi >= 0x80000000:
      sig = p_hi;  sticky = p_lo;  exp = t_exp + 1
  else:
      sig = (p_hi << 1) | (p_lo >> 31);  sticky = p_lo << 1;  exp = t_exp
  return pack_f32_u32(sign, exp, sig, sticky)
  ```
- **`pack_c(sign, C_q31) -> u32`:**
  ```text
  if C_q31 >= 0x80000000:
      return sign | 0x3f800000
  return pack_f32_u32(sign, -1, C_q31 << 1, 0)
  ```

#### `u32_sinf(xb) -> u32`

```text
sign = xb & 0x80000000
ax   = xb & 0x7fffffff
if ax >= 0x7f800000:
    return 0x7fc00000
if ax < 0x39800000:
    return (ax < 0x00800000) ? sign : xb
r = reduce_pio2_u32(ax)
u = mulhi_u32(r.t_hi, r.t_hi)
if (r.q & 1) == 0:
    s_sign = sign ^ (((r.q >> 1) ^ r.t_neg) << 31)
    return pack_ts(s_sign, r.t_sig, r.t_exp, eval_S_minimax(u))
else:
    s_sign = sign ^ ((r.q >> 1) << 31)
    return pack_c(s_sign, eval_C_minimax(u))
```

#### `u32_cosf(xb) -> u32`

```text
ax = xb & 0x7fffffff
if ax >= 0x7f800000:
    return 0x7fc00000
if ax < 0x39800000:
    return 0x3f800000
r  = reduce_pio2_u32(ax)
u  = mulhi_u32(r.t_hi, r.t_hi)
qc = (r.q + 1) & 3
if (qc & 1) == 0:
    c_sign = ((qc >> 1) ^ r.t_neg) << 31
    return pack_ts(c_sign, r.t_sig, r.t_exp, eval_S_minimax(u))
else:
    c_sign = (qc >> 1) << 31
    return pack_c(c_sign, eval_C_minimax(u))
```

#### `u32_sincosf(xb) -> (s, c)`

Shares one range reduction and `u = mulhi_u32(r.t_hi, r.t_hi)` while producing
the exact same bits as `(u32_sinf(xb), u32_cosf(xb))` for every `xb`:

```text
sign = xb & 0x80000000
ax   = xb & 0x7fffffff
if ax >= 0x7f800000:
    return (0x7fc00000, 0x7fc00000)
if ax < 0x39800000:
    return ((ax < 0x00800000) ? sign : xb, 0x3f800000)
r     = reduce_pio2_u32(ax)
u     = mulhi_u32(r.t_hi, r.t_hi)
S_val = eval_S_minimax(u)
C_val = eval_C_minimax(u)
qc    = (r.q + 1) & 3
if (r.q & 1) == 0:
    s = pack_ts(sign ^ (((r.q >> 1) ^ r.t_neg) << 31), r.t_sig, r.t_exp, S_val)
    c = pack_c((qc >> 1) << 31, C_val)
else:
    s = pack_c(sign ^ ((r.q >> 1) << 31), C_val)
    c = pack_ts(((qc >> 1) ^ r.t_neg) << 31, r.t_sig, r.t_exp, S_val)
return (s, c)
```

#### `u32_tanf(xb) -> u32`

```text
sign = xb & 0x80000000
ax   = xb & 0x7fffffff
if ax >= 0x7f800000:
    return 0x7fc00000
if ax < 0x39800000:
    return (ax < 0x00800000) ? sign : xb
r     = reduce_pio2_u32(ax)
u     = mulhi_u32(r.t_hi, r.t_hi)
S_q31 = eval_S_minimax(u)
C_q31 = eval_C_minimax(u)

(p_hi, p_lo) = mul32x32(r.t_sig, S_q31)
if p_hi >= 0x80000000:
    s_sig = p_hi;  s_exp = r.t_exp + 1
else:
    s_sig = (p_hi << 1) | (p_lo >> 31);  s_exp = r.t_exp

if C_q31 >= 0x80000000:
    c_sig = 0x80000000;  c_exp = 0
else:
    c_sig = C_q31 << 1;  c_exp = -1

t_sign = sign ^ ((r.t_neg ^ (r.q & 1)) << 31)
if (r.q & 1) == 0:
    (d_sig, d_rem, d_adj) = div_norm_q32(s_sig, c_sig)
    return pack_f32_u32(t_sign, s_exp - c_exp + d_adj, d_sig, d_rem)
else:
    (d_sig, d_rem, d_adj) = div_norm_q32(c_sig, s_sig)
    return pack_f32_u32(t_sign, c_exp - s_exp + d_adj, d_sig, d_rem)
```

#### `u32_atan2f(yb, xb) -> u32`

1. Special values and flush-to-zero classification:
   ```text
   sy = yb & 0x80000000;  ay = yb & 0x7fffffff
   sx = xb & 0x80000000;  ax = xb & 0x7fffffff
   if ay > 0x7f800000 || ax > 0x7f800000:
       return 0x7fc00000
   if ay < 0x00800000: ay = 0
   if ax < 0x00800000: ax = 0
   if ay == 0:          return (sx != 0) ? (sy | PI_F32) : sy
   if ax == 0:          return sy | PI_2_F32
   if ay == 0x7f800000:
       if ax == 0x7f800000:
           return sy | ((sx != 0) ? TPI_4_F32 : PI_4_F32)
       return sy | PI_2_F32
   if ax == 0x7f800000: return (sx != 0) ? (sy | PI_F32) : sy
   if ay == ax:         return sy | ((sx != 0) ? TPI_4_F32 : PI_4_F32)
   ```
2. Unpack normal operands, fold into the first octant ($z = \min(|y|, |x|) / \max(|y|, |x|) < 1$),
   and compute normalized `(z_sig, z_exp)` plus rounded Q0.32 `z_q32`:
   ```text
   ey    = i32(ay >> 23) - 127
   y_sig = ((ay & 0x007fffff) | 0x00800000) << 8
   ex    = i32(ax >> 23) - 127
   x_sig = ((ax & 0x007fffff) | 0x00800000) << 8

   swap    = (ay > ax) ? 1 : 0
   num_sig = (swap != 0) ? x_sig : y_sig
   den_sig = (swap != 0) ? y_sig : x_sig
   num_e   = (swap != 0) ? ex : ey
   den_e   = (swap != 0) ? ey : ex

   (z_sig, z_rem, z_adj) = div_norm_q32(num_sig, den_sig)
   z_exp = num_e - den_e + z_adj

   z_q32 = 0
   if z_exp >= -32:
       sh = u32(-1 - z_exp)
       if sh == 0:
           z_q32 = z_sig
       else:
           z_q32 = (z_sig >> sh) + ((z_sig >> (sh - 1)) & 1)
   ```
3. Evaluate $\arctan(z)$ via either the direct polynomial ($z \le 2 - \sqrt{3}$)
   or the single-split $\pi / 6$ identity
   $\arctan(z) = \frac{\pi}{6} + \arctan\!\left(\frac{\sqrt{3} z - 1}{\sqrt{3} + z}\right)$:
   ```text
   if z_q32 <= TAN_PI_12_Q32:
       u     = mulhi_u32(z_q32, z_q32)
       P_q31 = eval_atan_P(u)
       (p_hi, p_lo) = mul32x32(z_sig, P_q31)
       lz = clz(p_hi)
       if lz == 0:
           at_sig = p_hi;  at_sticky = p_lo | z_rem;  at_exp = z_exp + 1
       else:
           at_sig    = (p_hi << lz) | (p_lo >> (32 - lz))
           at_sticky = (p_lo << lz) | z_rem
           at_exp    = z_exp + 1 - i32(lz)
       if swap == 0 && sx == 0:
           return pack_f32_u32(sy, at_exp, at_sig, at_sticky)
       if at_exp >= -30:
           sh     = u32(1 - at_exp)
           at_q30 = (at_sig >> sh) + ((at_sig >> (sh - 1)) & 1)
       else:
           at_q30 = 0
   else:
       (sz_hi, sz_lo) = mul32x32(SQRT3_Q31, z_q32)
       if sz_hi >= 0x80000000:
           w_neg  = 0
           num_hi = sz_hi - 0x80000000
           num_lo = sz_lo
       else:
           w_neg  = 1
           bw     = (sz_lo != 0) ? 1 : 0
           num_lo = 0 - sz_lo
           num_hi = 0x80000000 - sz_hi - bw
       n_hi    = num_hi >> 1
       n_lo    = (num_hi << 31) | (num_lo >> 1)
       den_q30 = SQRT3_Q30 + (z_q32 >> 2)
       (w_q32, _) = div64_32_norm(n_hi, n_lo, den_q30)
       u      = mulhi_u32(w_q32, w_q32)
       P_q31  = eval_atan_P(u)
       (aw_hi, aw_lo) = mul32x32(w_q32, P_q31)
       aw_q31 = aw_hi + (aw_lo >> 31)
       at_q31 = (w_neg != 0) ? (PI_6_Q31 - aw_q31) : (PI_6_Q31 + aw_q31)
       if swap == 0 && sx == 0:
           lz = clz(at_q31)
           return pack_f32_u32(sy, -i32(lz), at_q31 << lz, 0)
       at_q30 = (at_q31 >> 1) + (at_q31 & 1)
   ```
4. Reconstruct the quadrant and pack:
   ```text
   if swap != 0:
       res_q30 = (sx == 0) ? (PI_2_Q30 - at_q30) : (PI_2_Q30 + at_q30)
   else:
       res_q30 = PI_Q30 - at_q30
   lz = clz(res_q30)
   return pack_f32_u32(sy, 1 - i32(lz), res_q30 << lz, 0)
   ```

### Worst `binary32` cancellation vectors

The five finite IEEE 754 binary32 values closest to a nonzero integer multiple
of $\pi / 2$ (up to 30 bits of range-reduction cancellation), with their exact
expected 32-bit `sin`, `cos` and `tan` bit patterns:

| Input (`u32`) | Approximate value | `u32_sinf` | `u32_cosf` | `u32_tanf` |
| ------------- | ----------------- | ---------- | ---------- | ---------- |
| `0x6f79be45` | `7.72917892e+28` | `0x3f800000` | `0xb0ddeea9` | `0xce13a60e` |
| `0x50a3e87f` | `2.19993846e+10` | `0x3f800000` | `0xb10a4ed8` | `0xcdeceba8` |
| `0x6ff9be45` | `1.54583578e+29` | `0xb15deea9` | `0xbf800000` | `0x315deea9` |
| `0x5123e87f` | `4.39987692e+10` | `0xb18a4ed8` | `0xbf800000` | `0x318a4ed8` |
| `0x437ce5f1` | `252.898209` | `0x3f800000` | `0xb18fd1de` | `0xcd63d737` |
