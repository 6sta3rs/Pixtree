//! Zakładka Język: język programu (karty z flagami) i język, w którym pisze AI.
use super::*;
use eframe::egui::{self, Painter, Rect, Sense, Ui};

/// Flaga brytyjska 18×12 rysowana ręcznie: liczona z geometrii gubi skośne pasy.
const UK: [&str; 12] = {
    const T: [&str; 4] = ["wrwbbbbwrrwbbbbwrw", "bwwrwbbwrrwbbwrwwb", "bbbwrwbwrrwbwrwbbb", "bbbbbwrwrrwrwbbbbb"];
    [
        T[0],
        T[1],
        T[2],
        T[3],
        "wwwwwwwwwwwwwwwwww",
        "rrrrrrrrrrrrrrrrrr",
        "rrrrrrrrrrrrrrrrrr",
        "wwwwwwwwwwwwwwwwww",
        T[3],
        T[2],
        T[1],
        T[0],
    ]
};
/// "pl", "en" albo "sys" (okno Windows); `s` to wielkość piksela flagi 18×12.
pub(crate) fn flag(p: &Painter, code: &str, x: f32, y: f32, s: f32) {
    let r = r4(x, y, 18.0 * s, 12.0 * s);
    match code {
        "pl" => {
            fill(p, r4(x, y, r.width(), r.height() / 2.0), WH);
            fill(p, r4(x, y + r.height() / 2.0, r.width(), r.height() / 2.0), h(0xDC143C))
        }
        "en" => {
            // siatka bez wygładzania krawędzi, inaczej piksele 1×1 bledną
            let px = p.ctx().pixels_per_point();
            let sn = |v: f32| (v * px).round() / px;
            let mut m = egui::Mesh::default();
            for (j, row) in UK.iter().enumerate() {
                for (i, ch) in row.bytes().enumerate() {
                    let c = match ch {
                        b'b' => h(0x012169),
                        b'w' => WH,
                        _ => h(0xC8102E),
                    };
                    let (a, b) = (
                        egui::pos2(sn(x + i as f32 * s), sn(y + j as f32 * s)),
                        egui::pos2(sn(x + (i + 1) as f32 * s), sn(y + (j + 1) as f32 * s)),
                    );
                    m.add_colored_rect(Rect::from_min_max(a, b), c)
                }
            }
            p.add(m);
        }
        _ => {
            let q = (r.height() - s) / 2.0;
            let x0 = x + (r.width() - r.height()) / 2.0;
            for i in 0..4 {
                let (cx, cy) = (x0 + (i % 2) as f32 * (q + s), y + (i / 2) as f32 * (q + s));
                fill(p, r4(cx, cy, q, q), h(0x3E9DFF))
            }
        }
    }
}
pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    tb(p, x, y, tr!("Język programu", "App language"), WH, 15.0);
    t(p, x, y + 20.0, tr!("Zmiana działa od razu.", "Changes apply right away."), DIM, 12.0);
    y += 44.0;
    let polish = !px_core::lang::system_english();
    let now = match (polish, px_core::lang::en()) {
        (true, false) => "Teraz: polski, jak Windows",
        (false, false) => "Teraz: angielski, jak Windows",
        (true, true) => "Now: Polish, as Windows",
        (false, true) => "Now: English, as Windows",
    };
    let cards = [
        ("sys", tr!("Systemowy", "System"), now),
        ("pl", "Polski", "Zawsze po polsku"),
        ("en", "English", "Always in English"),
    ];
    let cw = ((e - x - 32.0) / 3.0).min(290.0);
    for (i, (code, name, sub)) in cards.iter().enumerate() {
        let c = Rect::from_min_size(egui::pos2(x + i as f32 * (cw + 16.0), y), egui::vec2(cw, 84.0));
        let re = ui.interact(c, ui.scope_id().with(("lang", i)), Sense::click());
        let on = a.s.lang as usize == i;
        re.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, *name));
        boxed(p, c, if on || re.hovered() { CARD } else { PAN }, if on { WH } else { EDGE });
        radio(p, c.left() + 20.0, c.top() + 22.0, on);
        tb(p, c.left() + 36.0, c.top() + 22.0, name, WH, 13.0);
        t(p, c.left() + 36.0, c.top() + 42.0, sub, TX, 12.0);
        let ex = if *code == "en" || (*code == "sys" && !polish) {
            "Scan · Free · Move"
        } else {
            "Skanuj · Wolne · Przenieś"
        };
        t(p, c.left() + 36.0, c.top() + 66.0, ex, DIM, 11.0);
        flag(p, code, c.right() - 50.0, c.top() + 12.0, 2.0);
        if *code == "sys" {
            flag(p, if polish { "pl" } else { "en" }, c.right() - 32.0, c.top() + 42.0, 1.0)
        }
        if re.clicked() {
            a.set_lang(i as u8)
        }
    }
    y += 116.0;
    tb(p, x, y, tr!("Język AI", "AI language"), WH, 15.0);
    y += 24.0;
    let opt = options(p, x, e);
    // cztery spacje robią miejsce na flagę przed nazwą języka
    let base = [tr!("jak program", "as the app"), "    po polsku", "    in English"];
    let sx = x + 430.0f32.min((e - x) * 0.45);
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Agent odpowiada", "Agent replies"),
        tr!("W czacie z uwagami i w opisach propozycji", "In the notes chat and in proposals"),
        &base,
        a.s.ai_lang as usize,
    ) {
        a.s.ai_lang = i as u8
    }
    flags_on(p, sx, y - 32.0, &base);
    let names = [base[0], base[1], base[2], tr!("zostaw jak są", "keep as they are")];
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Nazwy, które proponuje agent", "Names the agent suggests"),
        tr!("Np. gdy porządkuje foldery w Downloads", "e.g. when it tidies folders in Downloads"),
        &names,
        a.s.ai_names as usize,
    ) {
        a.s.ai_names = i as u8
    }
    flags_on(p, sx, y - 32.0, &names);
    y += 20.0;
    let r = r4(x, y, (e - x).min(640.0), 62.0);
    boxed(p, r, h(0x1A1F27), h(0x2F4A6E));
    tb(p, x + 12.0, y + 18.0, tr!("Język programu i AI są osobno", "App and AI languages are separate"), WH, 12.0);
    t(
        p,
        x + 12.0,
        y + 40.0,
        tr!(
            "Program może być po polsku, a agent nazwie foldery po angielsku (Projects, Media).",
            "The app can be in Polish while the agent names folders in English (Projects, Media)."
        ),
        TX,
        12.0,
    );
}
fn radio(p: &Painter, cx: f32, cy: f32, on: bool) {
    p.circle_stroke(egui::pos2(cx, cy), 7.0, egui::Stroke::new(1.0, if on { WH } else { DIM }));
    if on {
        p.circle_filled(egui::pos2(cx, cy), 3.5, WH);
    }
}
/// Małe flagi w przełączniku: tam, gdzie opcja zaczyna się od spacji, w kolejności PL, EN.
fn flags_on(p: &Painter, mut x: f32, cy: f32, opts: &[&str]) {
    for l in opts {
        if l.starts_with(' ') {
            flag(p, if l.contains("polsku") { "pl" } else { "en" }, x + 9.0, cy - 6.0, 1.0)
        }
        x += (w(l, 12.0) + 18.0).round() + 4.0
    }
}
