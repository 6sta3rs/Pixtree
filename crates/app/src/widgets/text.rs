//! Czcionki i pisanie: szerokość, przycinanie, wyrównanie.
use super::*;
use eframe::egui::{self, text::LayoutJob, *};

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
        s.visuals.weak_text_color = Some(DIM); // podpowiedzi w polach tekstowych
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
