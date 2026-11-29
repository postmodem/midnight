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
