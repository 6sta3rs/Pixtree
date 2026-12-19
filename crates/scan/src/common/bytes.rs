//! Odczyt liczb, czasu i nazw z surowych bajtów Windows.

/// Bajty little-endian spod `o`; None poza zakresem.
fn le<const N: usize>(b: &[u8], o: usize) -> Option<[u8; N]> {
    b.get(o..o.checked_add(N)?)?.try_into().ok()
}
pub(crate) fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    le(b, o).map(u16::from_le_bytes)
}
pub(crate) fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    le(b, o).map(u32::from_le_bytes)
}
pub(crate) fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    le(b, o).map(u64::from_le_bytes)
}

/// FILETIME -> sekundy od 1970
pub(crate) fn unix(ft: u64) -> u32 {
    (ft / 10_000_000).saturating_sub(11_644_473_600).min(u32::MAX as u64) as u32
}

/// UTF-16LE -> dopisane do `out` (pojedyncze surogaty zamieniane na U+FFFD)
pub(crate) fn utf8(b: &[u8], out: &mut String) {
    let it = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
    out.extend(char::decode_utf16(it).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)));
}
