//! Ikona okna.
use eframe::egui;

/// Ikona okna i paska zadań: ten sam znak co na ekranie startowym.
pub(crate) fn icon() -> egui::IconData {
    let (n, u) = (64usize, 4usize);
    let mut b = vec![0u8; n * n * 4];
    let mut q = |x: usize, y: usize, w: usize, h: usize, c: [u8; 3]| {
        for j in y..y + h {
            for i in x..x + w {
                let o = (j * n + i) * 4;
                b[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255])
            }
        }
    };
    q(0, 0, 16 * u, 16 * u, [0x11; 3]);
    for (x, y, w, h) in
        [(0, 0, 64, 5), (0, 59, 64, 5), (0, 0, 5, 64), (59, 0, 5, 64), (31, 0, 5, 64), (0, 39, 34, 5), (33, 25, 31, 5)]
    {
        q(x, y, w, h, [255; 3])
    }
    q(9, 9, 18, 26, [0x4D, 0xA6, 0xFF]);
    q(40, 9, 15, 12, [0xFF, 0x4D, 0xB8]);
    q(9, 48, 18, 7, [0xFF, 0xD4, 0x2A]);
    q(40, 34, 15, 21, [0x35, 0xE0, 0x7F]);
    egui::IconData { rgba: b, width: n as u32, height: n as u32 }
}
