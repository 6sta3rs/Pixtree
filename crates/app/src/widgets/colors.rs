//! Paleta programu i kolory typów plików.
use crate::icons::Ic;
use eframe::egui::*;

pub(crate) const fn h(x: u32) -> Color32 {
    Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8)
}
pub const BG: Color32 = h(0x111111);
pub const PAN: Color32 = h(0x181818);
pub const CARD: Color32 = h(0x1C1C1C);
pub const HEAD: Color32 = h(0x1E1E1E);
pub const THEAD: Color32 = h(0x151515);
pub const LN: Color32 = h(0x2E2E2E);
pub const BTN: Color32 = h(0x232323);
pub const EDGE: Color32 = h(0x3A3A3A);
pub const EDGE2: Color32 = h(0x4A4A4A);
pub const SELB: Color32 = h(0x2C2C2C);
pub const SOFT: Color32 = h(0x202020);
pub const HOV: Color32 = h(0x1A1A1A);
pub const GD: Color32 = h(0x5C5C5C);
pub const TX: Color32 = h(0xDDDDDD);
pub const DIM: Color32 = h(0x8E8E8E);
pub const GREY: Color32 = h(0x6A6A6A);
pub const WH: Color32 = Color32::WHITE;
pub const BAR: Color32 = h(0xB0B0B0);
pub const OFF: Color32 = h(0x2A2A2A);
pub const MV: Color32 = h(0x4DA6FF);
pub const RM: Color32 = h(0xFF5F5F);
pub const AD: Color32 = h(0x35E07F);
pub const RN: Color32 = h(0xFF9D3B);
pub const HIT: Color32 = h(0xFFD42A);
pub const RD: Color32 = h(0x14D9C0);
pub const WR: Color32 = h(0xFF9A3C);
pub const STAY: Color32 = h(0x4C4E52);
/// kolory kolejnych dysków docelowych: D niebieski, E fioletowy, dalej jak w projekcie
pub const DISKS: [Color32; 5] = [MV, h(0xB98CFF), h(0x14D9C0), h(0xFF7AC0), h(0xCFE02B)];
pub const CW: f32 = 0.5859;
/// kolory flag planów, w kolejności z okienka planów
pub const FLAGS: [Color32; 8] = [MV, AD, h(0xB98CFF), RM, RN, HIT, RD, TX];
pub fn cat_color(c: px_tools::Cat) -> Color32 {
    use px_tools::Cat::*;
    match c {
        Video => h(0x9466FF),
        Image => h(0xFF4DB8),
        Audio => h(0xD07BFF),
        Code => h(0xFF6464),
        Archive => h(0xCFE02B),
        Data => h(0x14D9C0),
        App => h(0xFF9A3C),
        System => h(0x3E9DFF),
        Other => h(0x7C818E),
    }
}
pub fn cat_icon(c: px_tools::Cat) -> Ic {
    use px_tools::Cat::*;
    match c {
        Video => Ic::Video,
        Image => Ic::Image,
        Audio => Ic::Audio,
        Code => Ic::Code,
        Archive => Ic::Archive,
        Data => Ic::Data,
        App => Ic::App,
        System => Ic::System,
        Other => Ic::File,
    }
}
pub fn mix(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| if k > 0.0 { v as f32 + (255.0 - v as f32) * k } else { v as f32 * (1.0 + k) } as u8;
    h((f(c.r()) as u32) << 16 | (f(c.g()) as u32) << 8 | f(c.b()) as u32)
}
