/// KeyBeep byte-to-frequency encoding.
///
/// Each byte is split into three bit groups:
///
///   ```text
///   Byte: [ C C | M M M | D D D ]
///          7  6   5 4 3   2 1 0
///   ```
///
///   - Bits 7-6 (2 bits): **Category** (0-3) -> low frequency
///   - Bits 5-3 (3 bits): **Mid value** (0-7) -> mid frequency
///   - Bits 2-0 (3 bits): **Detail**    (0-7) -> high frequency
///
/// This gives 4 x 8 x 8 = 256 unique tone triplets covering all byte values.
///
/// Frequencies are prime numbers chosen to minimize harmonic relationships,
/// following DTMF's principle of using non-harmonically-related frequencies.
/// The mid and high ranges deliberately overlap around 1000-1150 Hz so the
/// tones interleave rather than sitting in isolated octaves.
///
/// Notable properties for ASCII text:
///   - Uppercase and lowercase letters share the same category tone (1) and
///     detail tone, differing only in the mid tone. This makes case changes
///     audible as a single-tone shift.
///   - Printable ASCII (0x20-0x7E) uses only categories 0 and 1.

/// Low "category" frequencies: 4 primes in the ~277-397 Hz range.
pub const LOW_FREQS: [f64; 4] = [277.0, 313.0, 353.0, 397.0];

/// Mid frequencies: 8 primes in the ~541-1109 Hz range.
pub const MID_FREQS: [f64; 8] = [541.0, 601.0, 659.0, 733.0, 811.0, 907.0, 1009.0, 1109.0];

/// High "detail" frequencies: 8 primes in the ~1049-2039 Hz range.
/// The low end overlaps with the upper mid range intentionally.
pub const HIGH_FREQS: [f64; 8] = [
    1049.0, 1153.0, 1277.0, 1399.0, 1543.0, 1693.0, 1861.0, 2039.0,
];

/// Decode a byte into its three component frequencies.
pub fn byte_to_freqs(b: u8) -> (f64, f64, f64) {
    let cat = (b >> 6) as usize;
    let mid = ((b >> 3) & 0x07) as usize;
    let det = (b & 0x07) as usize;
    (LOW_FREQS[cat], MID_FREQS[mid], HIGH_FREQS[det])
}

/// Print the full encoding map to stdout.
pub fn print_map() {
    println!("KeyBeep Encoding Map");
    println!("====================");
    println!();
    println!("Byte layout: [CC_MMM_DDD]");
    println!("  CC  (bits 7-6) -> Low tone  (4 categories)");
    println!("  MMM (bits 5-3) -> Mid tone  (8 values)");
    println!("  DDD (bits 2-0) -> High tone (8 values)");
    println!();
    println!("Low frequencies:");
    for (i, f) in LOW_FREQS.iter().enumerate() {
        println!("  {}: {:>6.0} Hz", i, f);
    }
    println!();
    println!("Mid frequencies:");
    for (i, f) in MID_FREQS.iter().enumerate() {
        println!("  {}: {:>6.0} Hz", i, f);
    }
    println!();
    println!("High frequencies:");
    for (i, f) in HIGH_FREQS.iter().enumerate() {
        println!("  {}: {:>6.0} Hz", i, f);
    }
    println!();
    println!("Printable ASCII mapping:");
    println!(
        "  {:>4}  {:>6}  {:>7}   {:>6} + {:>6} + {:>6}",
        "Char", "Hex", "C_M_D", "Low", "Mid", "High"
    );
    println!("  {:-<4}  {:-<6}  {:-<7}   {:-<6}   {:-<6}   {:-<6}", "", "", "", "", "", "");
    for b in 0x00u8..=0x7F {
        let (lo, mi, hi) = byte_to_freqs(b);
        let cat = b >> 6;
        let mid = (b >> 3) & 0x07;
        let det = b & 0x07;
        let label = byte_label(b);
        println!(
            "  {:>4}  0x{:02X}    {}_{}_{}   {:>6.0} + {:>6.0} + {:>6.0}",
            label, b, cat, mid, det, lo, mi, hi
        );
    }
}

/// Human-readable label for a byte value.
fn byte_label(b: u8) -> String {
    match b {
        0x00 => "NUL".into(),
        0x07 => "BEL".into(),
        0x08 => "BS".into(),
        0x09 => "TAB".into(),
        0x0A => "LF".into(),
        0x0D => "CR".into(),
        0x1B => "ESC".into(),
        0x20 => "SP".into(),
        0x7F => "DEL".into(),
        0x01..=0x06 | 0x0B..=0x0C | 0x0E..=0x1A | 0x1C..=0x1F => {
            format!("^{}", (b + 0x40) as char)
        }
        0x21..=0x7E => format!("'{}'", b as char),
        _ => format!("x{:02X}", b),
    }
}
