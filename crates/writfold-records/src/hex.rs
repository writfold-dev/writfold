//! Bytes as lower-case hexadecimal.

/// Each byte as two lower-case hexadecimal digits.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "tauten::ensures postcondition expression; each byte formats to two ASCII hex digits"
)]
#[tauten::pure]
#[tauten::ensures(result.len() == bytes.len() * 2)]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
}
