//! Bytes as lower-case hexadecimal.

/// Each byte as two lower-case hexadecimal digits.
#[tauten::ensures(result.len() == bytes.len() * 2)]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
}
