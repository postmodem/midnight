//! The decode table of `docs/srgb.md`, which defines the linear light of
//! each sRGB byte, and `midnight_srgb.h`, the table as the runtime reads it.

/// The text of `docs/srgb.md`.
const TEXT: &str = include_str!("../docs/srgb.md");

/// The bits of `D[k]` for `k` from 0 to 255: the lines of the file that
/// give `k`, `0x` and eight hexadecimal digits, and a decimal, in order.
pub fn table() -> Vec<u32> {
    parse(TEXT).expect("docs/srgb.md holds the table")
}

/// The table of `text`, or why it has none: exactly 256 entries, each `k`
/// in order.
fn parse(text: &str) -> Result<Vec<u32>, String> {
    let mut bits = Vec::with_capacity(256);
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [k, hex, decimal] = words[..] else {
            continue;
        };
        let (Ok(k), Some(hex)) = (k.parse::<usize>(), hex.strip_prefix("0x")) else {
            continue;
        };
        if k != bits.len() {
            return Err(format!("entry {k} where {} belongs", bits.len()));
        }
        let value = u32::from_str_radix(hex, 16).map_err(|_| format!("bits of {k}: {hex}"))?;
        if hex.len() != 8 || decimal.parse::<f32>().map(f32::to_bits) != Ok(value) {
            return Err(format!("entry {k}: {hex} and {decimal} differ"));
        }
        bits.push(value);
    }
    if bits.len() != 256 {
        return Err(format!("{} entries, not 256", bits.len()));
    }
    Ok(bits)
}

/// The text of `midnight_srgb.h`: `mn_srgb_bits`, the bits of the decode
/// table.
pub fn header() -> String {
    let mut out = String::from(
        "/*\n * The decode table of light, D[k], as the bits of 32-bit floats: made\n \
         * by midnight from docs/srgb.md, which defines it. Only\n \
         * midnight_render_2d.c includes it.\n */\n\n\
         static const uint32_t mn_srgb_bits[256] = {\n",
    );
    for row in table().chunks(4) {
        let words: Vec<String> = row.iter().map(|bits| format!("0x{bits:08x}u")).collect();
        out.push_str(&format!("    {},\n", words.join(", ")));
    }
    out.push_str("};\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file's bits are the formula of `docs/srgb.md` computed at 64
    /// bits and rounded to the nearest 32-bit float, and increase.
    #[test]
    fn the_table_is_the_formula() {
        let bits = table();
        for (k, &b) in bits.iter().enumerate() {
            let s = k as f64 / 255.0;
            let v = if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            };
            assert_eq!(b, (v as f32).to_bits(), "D[{k}]");
            if k > 0 {
                assert!(f32::from_bits(bits[k - 1]) < f32::from_bits(b), "D[{k}]");
            }
        }
        assert_eq!(bits[0], 0);
        assert_eq!(bits[255], 1.0f32.to_bits());
    }

    #[test]
    fn a_table_out_of_order_is_refused() {
        assert!(parse("  0 0x00000000 0\n  2 0x3a1f22b4 0.000607054\n").is_err());
        assert!(parse("  0 0x00000001 0\n").is_err());
        assert!(parse("  0 0x00000000 0\n").is_err());
    }

    #[test]
    fn the_header_holds_every_entry() {
        let header = header();
        assert!(header.contains("0x399f22b4u"));
        assert!(header.contains("0x3f800000u,\n};"));
        assert_eq!(header.matches("u,").count(), 256);
    }
}
