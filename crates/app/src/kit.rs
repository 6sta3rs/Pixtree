//! Kolory, tekst, ikony i przyciski dokładnie jak w projekcie.
use crate::icons::{Ic, ICONS};
use eframe::egui::{self, epaint::Mesh, text::LayoutJob, *};

const fn h(x: u32) -> Color32 {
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

pub fn fonts(ctx: &Context) {
    let mut f = FontDefinitions::default();
    for (name, file) in [
        ("cascadia", "CascadiaMono.ttf"),
        ("consolas", "consola.ttf"),
        ("segoe", "segoeui.ttf"),
        ("symbol", "seguisym.ttf"),
    ]
    .iter()
    .rev()
    {
        let p = std::path::Path::new(&std::env::var("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts").join(file);
        if let Ok(b) = std::fs::read(p) {
            f.font_data.insert(name.to_string(), std::sync::Arc::new(FontData::from_owned(b)));
            for fam in [FontFamily::Monospace, FontFamily::Proportional] {
                let v = f.families.entry(fam).or_default();
                let at = if matches!(*name, "segoe" | "symbol") { v.len() } else { 0 };
                v.insert(at, name.to_string());
            }
        }
    }
    ctx.set_fonts(f);
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.visuals.panel_fill = BG;
        s.visuals.window_fill = BG;
        s.visuals.selection.bg_fill = h(0x3A4A5A);
        s.visuals.text_cursor.stroke = Stroke::new(1.0, WH);
        s.interaction.selectable_labels = false;
    });
}

pub fn w(s: &str, size: f32) -> f32 {
    s.chars().count() as f32 * size * CW
}
pub fn elide(s: &str, size: f32, max: f32) -> std::borrow::Cow<'_, str> {
    let n = (max / (size * CW)).floor().max(0.0) as usize;
    if s.chars().count() <= n {
        s.into()
    } else if n == 0 {
        "".into()
    } else {
        (s.chars().take(n - 1).collect::<String>() + "…").into()
    }
}
/// Tekst wyrównany do lewej, `cy` to środek wiersza. Zwraca prawą krawędź.
pub fn t(p: &Painter, x: f32, cy: f32, s: &str, c: Color32, size: f32) -> f32 {
    text(p, x, cy, s, c, size, false)
}
pub fn tb(p: &Painter, x: f32, cy: f32, s: &str, c: Color32, size: f32) -> f32 {
    text(p, x, cy, s, c, size, true)
}
pub fn tr(p: &Painter, x: f32, cy: f32, s: &str, c: Color32, size: f32) -> f32 {
    let l = x - w(s, size);
    text(p, l, cy, s, c, size, false);
    l
}
pub fn trb(p: &Painter, x: f32, cy: f32, s: &str, c: Color32, size: f32) -> f32 {
    let l = x - w(s, size);
    text(p, l, cy, s, c, size, true);
    l
}
pub fn tm(p: &Painter, x: f32, cy: f32, s: &str, c: Color32, size: f32, max: f32) -> f32 {
    t(p, x, cy, &elide(s, size, max), c, size)
}
pub fn tc(p: &Painter, r: Rect, s: &str, c: Color32, size: f32) {
    let s = elide(s, size, r.width());
    t(p, r.center().x - w(&s, size) / 2.0, r.center().y, &s, c, size);
}
fn text(p: &Painter, x: f32, cy: f32, s: &str, c: Color32, size: f32, bold: bool) -> f32 {
    if s.is_empty() {
        return x;
    }
    let mut f = TextFormat { font_id: FontId::monospace(size), color: c, ..Default::default() };
    if bold {
        f.coords = egui::epaint::text::VariationCoords::new([("wght", 600.0)])
    }
    let mut j = LayoutJob::single_section(s.replace('\n', " "), f);
    j.wrap.max_width = f32::INFINITY;
    let g = p.ctx().fonts_mut(|f| f.layout_job(j));
    let r = x + g.size().x;
    let px = p.ctx().pixels_per_point();
    p.galley(pos2((x * px).round() / px, ((cy - g.size().y / 2.0) * px).round() / px), g, c);
    r
}

/// Ikona wyśrodkowana w (cx, cy), piksele zawsze na siatce ekranu.
pub fn ic(p: &Painter, i: Ic, cx: f32, cy: f32, c: Color32, s: f32) {
    let b = ICONS[i as usize];
    let px = p.ctx().pixels_per_point();
    let u = ((s * px).round().max(1.0)) / px;
    let sn = |v: f32| (v * px).round() / px;
    let (x0, y0) = (sn(cx - b[0].len() as f32 * u / 2.0), sn(cy - b.len() as f32 * u / 2.0));
    let dim = c.gamma_multiply(0.5);
    let mut m = Mesh::default();
    for (j, row) in b.iter().enumerate() {
        let row = row.as_bytes();
        let mut i = 0;
        while i < row.len() {
            let ch = row[i];
            let k = i;
            while i < row.len() && row[i] == ch {
                i += 1
            }
            if ch != b'.' {
                m.add_colored_rect(
                    Rect::from_min_max(
                        pos2(x0 + k as f32 * u, y0 + j as f32 * u),
                        pos2(x0 + i as f32 * u, y0 + (j + 1) as f32 * u),
                    ),
                    if ch == b'#' { c } else { dim },
                );
            }
        }
    }
    p.add(m);
}
pub fn cells(p: &Painter, x: f32, cy: f32, from: usize, to: usize, c: Color32, hh: f32) {
    let mut m = Mesh::default();
    for i in from..to {
        m.add_colored_rect(Rect::from_min_size(pos2(x + i as f32 * 5.0, (cy - hh / 2.0).round()), vec2(4.0, hh)), c)
    }
    p.add(m);
}
/// Pasek z kratek: wypełnione `c`, reszta ciemna.
pub fn bar(p: &Painter, x: f32, cy: f32, f: f32, c: Color32, n: usize, hh: f32) {
    if n == 0 {
        return;
    }
    let k = if f <= 0.0 || !f.is_finite() { 0 } else { ((f * n as f32).round() as usize).clamp(1, n) };
    cells(p, x, cy, 0, k, c, hh);
    cells(p, x, cy, k, n, OFF, hh);
}
pub fn fill(p: &Painter, r: Rect, c: Color32) {
    p.rect_filled(r, 0.0, c);
}
pub fn line(p: &Painter, x: f32, y: f32, w: f32) {
    fill(p, r4(x, y, w, 1.0), LN)
}
pub fn r4(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn boxed(p: &Painter, r: Rect, f: Color32, st: Color32) {
    p.rect(r, 3.0, f, Stroke::new(1.0, st), StrokeKind::Inside);
}

#[derive(Clone, Copy, PartialEq)]
pub enum St {
    Plain,
    Primary,
    Danger,
    Off,
}
pub fn button(ui: &Ui, r: Rect, label: &str, icon: Option<Ic>, st: St) -> bool {
    button_sz(ui, r, label, icon, st, 12.0)
}
pub fn button_sz(ui: &Ui, r: Rect, label: &str, icon: Option<Ic>, st: St, size: f32) -> bool {
    let re = ui.interact(
        r,
        ui.scope_id().with(("b", label, r.min.x as i32, r.min.y as i32)),
        if st == St::Off { Sense::hover() } else { Sense::click() },
    );
    re.widget_info(|| WidgetInfo::labeled(Role::Button, st != St::Off, label));
    let hov = re.hovered() && st != St::Off;
    let (f, bg, e) = match st {
        St::Plain => (TX, if hov { h(0x303030) } else { BTN }, if hov { GD } else { EDGE }),
        St::Primary => (BG, if hov { h(0xDDDDDD) } else { WH }, WH),
        St::Danger => (RM, if hov { h(0x2A1C1C) } else { BG }, RM),
        St::Off => (GD, BTN, LN),
    };
    let p = ui.painter();
    boxed(p, r, bg, e);
    let tw = w(label, size) + if icon.is_some() { 20.0 } else { 0.0 };
    let x = r.center().x - tw / 2.0;
    if let Some(i) = icon {
        ic(p, i, x + 7.0, r.center().y, f, 1.0)
    }
    t(p, x + if icon.is_some() { 20.0 } else { 0.0 }, r.center().y, label, f, size);
    re.clicked()
}
pub fn check(p: &Painter, x: f32, cy: f32, on: bool) {
    let r = r4(x, (cy - 6.0).round(), 12.0, 12.0);
    p.rect(
        r,
        2.0,
        if on { WH } else { Color32::TRANSPARENT },
        Stroke::new(1.0, if on { WH } else { DIM }),
        StrokeKind::Inside,
    );
    if on {
        ic(p, Ic::Check, r.center().x, r.center().y, BG, 1.0)
    }
}
/// Przełącznik. Zwraca (wybrany teraz, prawa krawędź).
pub fn seg(ui: &Ui, mut x: f32, cy: f32, opts: &[&str], sel: usize) -> (Option<usize>, f32) {
    let mut out = None;
    for (i, l) in opts.iter().enumerate() {
        let r = r4(x, cy - 11.0, (w(l, 12.0) + 18.0).round(), 22.0);
        let re = ui.interact(r, ui.scope_id().with(("seg", l, x as i32, cy as i32)), Sense::click());
        re.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, i == sel, *l));
        let on = i == sel;
        boxed(
            ui.painter(),
            r,
            if on {
                EDGE
            } else if re.hovered() {
                SOFT
            } else {
                Color32::TRANSPARENT
            },
            if on { GD } else { h(0x333333) },
        );
        t(ui.painter(), x + 9.0, cy, l, if on { WH } else { DIM }, 12.0);
        if re.clicked() {
            out = Some(i)
        }
        x = r.right() + 4.0;
    }
    (out, x)
}
/// "16 sie 2026, 09:10" skrócone: dziś 09:10 / wczoraj 18:02 / 12.12 09:15
pub fn when(secs: u64) -> String {
    let off = tz_offset();
    let now = now() as i64 + off;
    let s = secs as i64 + off;
    let (d, hm) = (s.div_euclid(86400), format!("{:02}:{:02}", s.rem_euclid(86400) / 3600, s.rem_euclid(3600) / 60));
    match now.div_euclid(86400) - d {
        0 => format!("dziś {hm}"),
        1 => format!("wczoraj {hm}"),
        _ => {
            let (_, m, d) = civil(d);
            format!("{d}.{m:02} {hm}")
        }
    }
}
pub fn date(secs: u64) -> String {
    let (y, m, d) = civil((secs as i64 + tz_offset()).div_euclid(86400));
    format!("{d:02}.{m:02}.{y}")
}
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, (doy - (153 * mp + 2) / 5 + 1) as u32)
}
/// Przesunięcie strefy w sekundach (z czasem letnim). ponytail: jedno dla wszystkich dat, o godzinę nie ta w drugiej połowie roku.
fn tz_offset() -> i64 {
    static O: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *O.get_or_init(|| {
        #[repr(C)]
        struct Tz {
            bias: i32,
            sname: [u16; 32],
            sd: [u16; 8],
            sbias: i32,
            dname: [u16; 32],
            dd: [u16; 8],
            dbias: i32,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetTimeZoneInformation(t: *mut Tz) -> u32;
        }
        let mut z: Tz = unsafe { std::mem::zeroed() };
        let k = unsafe { GetTimeZoneInformation(&mut z) };
        -60 * (z.bias + if k == 2 { z.dbias } else { z.sbias }) as i64
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_and_elide() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20806), (2026, 12, 19));
        assert_eq!(elide("abcdef", 10.0, 4.0 * 10.0 * CW + 0.1), "abc…");
        assert!(ICONS.iter().all(|i| i.iter().all(|r| r.len() == i[0].len())));
    }
}
