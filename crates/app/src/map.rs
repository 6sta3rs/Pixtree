//! Treemapa: kafelki, powiększanie, zaznaczanie (także ramką), menu i dymek.
use crate::{app::*, icons::Ic, kit::*, menu, pane, rows::*};
use eframe::egui::{self, epaint::Mesh, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use px_core::{fmt_num, fmt_size, plural, Id, Tree, ROOT};
use px_plan::Kind;
use px_tools::{Cat, Tile};
use std::sync::Arc;

#[derive(Default)]
pub struct MapState {
    /// folder pokazany na całej mapie
    pub root: Id,
    key: (u64, Id, [i32; 4], bool),
    tiles: Vec<Tile>,
    mesh: Option<Arc<Mesh>>,
    /// po usunięciu mapa czeka z nowym układem na następny klik, żeby nic nie uciekło spod kursora
    pub hold: bool,
    /// początek ramki zaznaczania
    lasso: Option<Pos2>,
}
const HEADBG: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);

fn quad(m: &mut Mesh, r: Rect, c: Color32) {
    let (a, b) = (mix(c, 0.22), mix(c, -0.16));
    let i = m.vertices.len() as u32;
    for (p, c) in [(r.left_top(), a), (r.right_top(), a), (r.right_bottom(), b), (r.left_bottom(), b)] {
        m.colored_vertex(p, c)
    }
    m.add_triangle(i, i + 1, i + 2);
    m.add_triangle(i, i + 2, i + 3);
}
fn tile_color(a: &App, t: &Tree, d: u8, x: &Tile) -> Color32 {
    if a.s.map_plan {
        return match a.ov.op_of(t, d, x.id).map(|(i, _)| (i, a.plan.ops[i].kind)) {
            Some((i, Kind::Move | Kind::Copy)) => pane::disk_color(a, a.ov.dst.get(&i).copied()),
            Some((_, Kind::Delete)) => RM,
            Some((_, Kind::Rename)) => RN,
            _ => STAY,
        };
    }
    if x.rest || t.get(x.id).is_dir() {
        return cat_color(Cat::Other);
    }
    cat_color(px_tools::category(t.name(x.id)))
}
/// Pasek nad mapą: kolor, legenda, wyżej, cały ekran, zamknij. Przeciąganie zmienia wysokość.
pub fn head(a: &mut App, ui: &Ui, r: Rect, area: Rect) {
    let p = ui.painter().with_clip_rect(r);
    fill(&p, r, HEAD);
    line(&p, r.left(), r.top(), r.width());
    line(&p, r.left(), r.bottom() - 1.0, r.width());
    let cy = r.center().y;
    let re = ui.interact(r, ui.scope_id().with("maphead"), Sense::click_and_drag());
    if re.hovered() || re.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical)
    }
    if let (true, Some(q)) = (re.dragged(), re.interact_pointer_pos()) {
        let h = (area.bottom() - q.y + r.height() / 2.0) / area.height();
        a.map_full = h > 0.94;
        a.s.map_h = h.clamp(0.12, 0.9);
        if h < 0.06 {
            a.s.map_open = false
        }
    }
    if re.double_clicked() {
        a.cmds.push(Cmd::MapFull)
    }
    ic(&p, Ic::Treemap, r.left() + 18.0, cy, WH, 1.0);
    tb(&p, r.left() + 33.0, cy, "Treemapa", WH, 12.0);
    t(&p, r.left() + 123.0, cy, "kolor:", DIM, 12.0);
    let (s, mut x) = seg(ui, r.left() + 176.0, cy, &["typ pliku", "plan"], a.s.map_plan as usize);
    if let Some(i) = s {
        a.s.map_plan = i == 1
    }
    let d = a.cur();
    if let Some(Some(t)) = a.trees.get(d as usize) {
        let root = a.disks[d as usize].map.root;
        if root != ROOT && (root as usize) < t.nodes.len() {
            let l = format!(
                "Wyżej: {}",
                if t.get(root).parent == ROOT {
                    a.disks[d as usize].letter().into()
                } else {
                    elide(t.name(t.get(root).parent), 12.0, 120.0)
                }
            );
            let bw = w(&l, 12.0) + 40.0;
            if button(ui, r4(x + 8.0, cy - 11.0, bw, 22.0), &l, Some(Ic::Undo), St::Plain) {
                a.cmds.push(Cmd::MapUp)
            }
            x += bw + 8.0;
        }
    }
    let mut rx = r.right() - 12.0;
    for (l, c) in [("zamknij", Cmd::Map), (if a.map_full { "zmniejsz" } else { "cały ekran" }, Cmd::MapFull)] {
        let b = r4(rx - w(l, 12.0) - 6.0, r.top(), w(l, 12.0) + 12.0, r.height());
        let re = ui.interact(b, ui.scope_id().with(l), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, l));
        tr(&p, rx, cy, l, if re.hovered() { WH } else { TX }, 12.0);
        if re.clicked() {
            a.cmds.push(c)
        }
        rx = b.left() - 12.0;
    }
    let leg: Vec<(Color32, String)> = if a.s.map_plan {
        let mut v: Vec<_> =
            a.ov.targets
                .iter()
                .map(|&t| (pane::disk_color(a, Some(t)), format!("na {}", a.disks[t as usize].letter())))
                .collect();
        v.push((RM, "usuwane".into()));
        v.push((STAY, "zostaje".into()));
        v
    } else {
        [
            (Cat::Video, "wideo"),
            (Cat::Image, "obrazy"),
            (Cat::Audio, "dźwięk"),
            (Cat::Data, "dane"),
            (Cat::App, "programy"),
            (Cat::System, "system"),
            (Cat::Code, "kod"),
            (Cat::Archive, "archiwa"),
            (Cat::Other, "inne"),
        ]
        .iter()
        .map(|(c, l)| (cat_color(*c), l.to_string()))
        .collect()
    };
    let lw: f32 = leg.iter().map(|l| w(&l.1, 11.0) + 24.0).sum();
    let lx = rx - 8.0 - lw;
    if lx > x + 60.0 {
        let mut y = lx;
        for (c, l) in leg {
            fill(&p, r4(y, cy - 4.0, 8.0, 8.0), c);
            t(&p, y + 12.0, cy, &l, DIM, 11.0);
            y += w(&l, 11.0) + 24.0
        }
        rx = lx;
    }
    let gx = (x + rx) / 2.0 - 22.0;
    if gx > x + 10.0 {
        for i in 0..9 {
            for j in 0..2 {
                fill(&p, r4(gx + i as f32 * 5.0, cy - 3.0 + j as f32 * 5.0, 2.0, 2.0), DIM)
            }
        }
    }
}

pub fn draw(a: &mut App, ui: &Ui, r: Rect, d: u8) {
    let p = ui.painter().with_clip_rect(r);
    let Some(tr) = a.trees[d as usize].clone() else {
        t(&p, r.left() + 16.0, r.top() + 24.0, "Brak skanu tego dysku.", DIM, 12.0);
        return;
    };
    if a.disks[d as usize].job.as_ref().is_some_and(|j| !j.load) {
        t(&p, r.left() + 16.0, r.top() + 24.0, "Mapa pojawi się po skanie.", DIM, 12.0);
        return;
    }
    let mut m = std::mem::take(&mut a.disks[d as usize].map);
    if m.root as usize >= tr.nodes.len() || tr.get(m.root).is_gone() {
        m.root = ROOT
    }
    let area = r.shrink(2.0);
    let key = (
        a.trev(),
        m.root,
        [area.left() as i32, area.top() as i32, area.width() as i32, area.height() as i32],
        a.s.map_plan,
    );
    if m.hold && (m.key.1, m.key.2, m.key.3) != (key.1, key.2, key.3) {
        m.hold = false
    }
    if m.mesh.is_none() || m.key != key && !m.hold {
        // podczas przeciągania paska nowy układ liczy się w każdej klatce, więc kafelki są wtedy większe
        let min = if ui.ctx().input(|i| i.pointer.primary_down()) && m.mesh.is_some() { 7.0 } else { 4.0 };
        m.tiles = px_tools::treemap(
            &tr,
            m.root,
            px_tools::Rect { x: area.left(), y: area.top(), w: area.width(), h: area.height() },
            min,
        );
        let mut mesh = Mesh::default();
        for x in &m.tiles {
            let q = rect(x);
            if x.header {
                mesh.add_colored_rect(q, EDGE);
                mesh.add_colored_rect(q.shrink(1.0), HEADBG)
            } else {
                mesh.add_colored_rect(q, BG);
                quad(
                    &mut mesh,
                    if q.width() > 3.0 && q.height() > 3.0 {
                        Rect::from_min_max(q.min, q.max - vec2(1.0, 1.0))
                    } else {
                        q
                    },
                    tile_color(a, &tr, d, x),
                )
            }
        }
        m.mesh = Some(Arc::new(mesh));
        m.key = if min > 4.0 { (0, 0, [0; 4], false) } else { key };
        if min > 4.0 {
            ui.ctx().request_repaint()
        }
    }
    p.add(egui::Shape::mesh(m.mesh.clone().unwrap()));
    for x in &m.tiles {
        if x.r.w < 34.0 || x.r.h < 13.0 || x.rest {
            continue;
        }
        let q = rect(x);
        let n = tr.get(x.id);
        let name = if x.id == m.root { tr.path(x.id) } else { tr.name(x.id).to_string() };
        let room = q.width() - 8.0;
        let full = format!("{name} {}", fmt_size(n.size));
        let s = if w(&full, 11.0) <= room { full } else { elide(&name, 11.0, room).into_owned() };
        if x.header {
            tb(&p, q.left() + 4.0, q.top() + 8.5, &s, WH, 11.0);
        } else if x.r.h > 18.0 {
            // biały napis na ciemnej plakietce: czytelny na każdym kolorze kafelka
            p.rect_filled(
                r4(q.left() + 1.0, q.top() + 1.0, (w(&s, 11.0) + 8.0).min(q.width() - 2.0), 15.0),
                0.0,
                Color32::from_black_alpha(170),
            );
            tb(&p, q.left() + 4.0, q.top() + 8.5, &s, WH, 11.0);
        }
    }
    if m.hold {
        for x in m.tiles.iter().filter(|x| !x.rest && tr.get(x.id).is_gone()) {
            let q = rect(x);
            p.rect(q, 0.0, BG, Stroke::new(1.0, GD), StrokeKind::Inside);
            if x.r.w > 60.0 && x.r.h > 30.0 {
                t(&p, q.left() + 6.0, q.top() + 10.0, "usunięte", DIM, 11.0);
                t(&p, q.left() + 6.0, q.top() + 24.0, &fmt_size(tr.get(x.id).size), DIM, 11.0);
            }
        }
    }
    // ---- mysz ----
    let re = ui.interact(r, ui.scope_id().with(("map", d)), Sense::click_and_drag());
    let ctx = ui.ctx().clone();
    let free = |q: Pos2| {
        ctx.layer_id_at(q).is_none_or(|l| l.order == egui::Order::Background || l.order == egui::Order::Tooltip)
    };
    let tiles = std::mem::take(&mut m.tiles);
    let at = |q: Pos2| {
        tiles
            .iter()
            .rev()
            .find(|x| rect(x).contains(q))
            .filter(|x| {
                let mut i = x.id;
                loop {
                    if tr.get(i).is_gone() {
                        return false;
                    }
                    if i == ROOT {
                        return true;
                    }
                    i = tr.get(i).parent
                }
            })
            .copied()
    };
    let sel: std::collections::HashSet<Id> = a
        .views
        .get(&d)
        .map(|v| {
            v.sel
                .iter()
                .filter(|k| k.0 == d)
                .filter_map(|k| if let RKey::Real(i) = k.1 { Some(i) } else { None })
                .collect()
        })
        .unwrap_or_default();
    let mods = ctx.input(|i| i.modifiers);
    if let Some(q) = re.interact_pointer_pos() {
        if re.clicked() {
            m.hold = false
        }
        if re.drag_started() {
            m.lasso = ctx.input(|i| i.pointer.press_origin())
        }
        if let Some(x) = at(q).filter(|x| !x.rest || re.double_clicked()) {
            let k = (d, RKey::Real(x.id));
            if re.double_clicked() {
                if tr.get(x.id).is_dir() {
                    m.root = x.id
                } else {
                    m.root = tr.get(x.id).parent
                }
            } else if re.clicked() || re.secondary_clicked() {
                a.focus = d;
                let keep = re.secondary_clicked() && sel.contains(&x.id);
                let v = a.view(d);
                if mods.command && re.clicked() {
                    if !v.sel.remove(&k) {
                        v.sel.insert(k);
                    }
                } else if !keep {
                    v.sel.clear();
                    v.sel.insert(k);
                }
                (v.active, v.anchor) = (Some(k), Some(k));
                if !a.map_full {
                    a.open_to(d, k)
                }
                if re.secondary_clicked() {
                    a.menu = Some(if x.id == ROOT { menu::disk_menu(a, d, q) } else { menu::row_menu(a, k, q, true) })
                }
            }
        }
    }
    if let Some(s) = m.lasso {
        if let Some(q) = ctx.pointer_latest_pos() {
            let z = Rect::from_two_pos(s, q);
            p.rect(z, 0.0, WH.gamma_multiply(0.08), Stroke::new(1.0, WH), StrokeKind::Inside);
            if ctx.input(|i| i.pointer.any_released()) {
                m.lasso = None;
                // całe kafelki wewnątrz ramki, bez tych schowanych w już zaznaczonym folderze
                let mut got: Vec<Id> = vec![];
                for x in tiles.iter().filter(|x| !x.rest && x.id != m.root && z.contains_rect(rect(x))) {
                    let mut p = tr.get(x.id).parent;
                    loop {
                        if got.contains(&p) {
                            break;
                        }
                        if p == ROOT {
                            got.push(x.id);
                            break;
                        }
                        p = tr.get(p).parent
                    }
                    if got.len() > 5000 {
                        break;
                    }
                }
                a.focus = d;
                let v = a.view(d);
                if !mods.command {
                    v.sel.clear()
                }
                v.sel.extend(got.iter().map(|&i| (d, RKey::Real(i))));
                if let Some(&i) = got.first() {
                    v.active = Some((d, RKey::Real(i)))
                }
            }
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            m.lasso = None
        }
    }
    let hov = ctx.pointer_hover_pos().filter(|q| r.contains(*q) && free(*q) && a.menu.is_none() && m.lasso.is_none());
    let tile = hov.and_then(at);
    // kółko: przybliż do folderu pod kursorem, oddal do rodzica
    if hov.is_some() {
        let dy = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| if let egui::Event::MouseWheel { delta, .. } = e { Some(delta.y) } else { None })
                .sum::<f32>()
        });
        if dy < 0.0 && m.root != ROOT {
            m.root = tr.get(m.root).parent
        }
        if dy > 0.0 {
            if let Some(x) = tile {
                let mut i = x.id;
                while i != ROOT && tr.get(i).parent != m.root {
                    i = tr.get(i).parent
                }
                if i != m.root && tr.get(i).is_dir() {
                    m.root = i
                }
            }
        }
    }
    for x in tiles.iter().filter(|x| !x.rest && sel.contains(&x.id)) {
        p.rect_stroke(rect(x), 0.0, Stroke::new(3.0, BG), StrokeKind::Inside);
        p.rect_stroke(rect(x), 0.0, Stroke::new(2.0, WH), StrokeKind::Inside);
    }
    if let (Some(x), Some(q)) = (tile, hov) {
        p.rect_stroke(rect(&x), 0.0, Stroke::new(1.0, WH), StrokeKind::Inside);
        a.hover = Some((d, RKey::Real(x.id)));
        let n = tr.get(x.id);
        let path = tr.path(x.id);
        let mut l = vec![pane::Line("gdzie", path.rsplit_once('\\').map_or(String::new(), |v| v.0.to_string()), DIM)];
        if x.rest {
            l.push(pane::Line("", "drobne pliki tego folderu".into(), TX))
        } else if n.is_dir() {
            l.push(pane::Line(
                "pliki",
                format!("{} {}", fmt_num(n.files as u64), plural(n.files as u64, "plik", "pliki", "plików")),
                TX,
            ))
        }
        if let Some((i, _)) = a.ov.op_of(&tr, d, x.id) {
            match a.plan.ops[i].kind {
                Kind::Delete => l.push(pane::Line("plan", "do usunięcia".into(), RM)),
                _ => {
                    if let Some(to) = a.cx().planned(d, x.id) {
                        l.push(pane::Line("dokąd", to, pane::disk_color(a, a.ov.dst.get(&i).copied())))
                    }
                }
            }
        }
        if let Some(w) = a.prot((d, RKey::Real(x.id))).filter(|_| x.id != ROOT) {
            l.push(pane::Line("ochrona", w, HIT))
        }
        pane::card(&ctx, q + vec2(16.0, 16.0), tr.name(x.id), &fmt_size(n.size), &l, EDGE2, 30.0);
    }
    m.tiles = tiles;
    a.disks[d as usize].map = m;
}
fn rect(x: &Tile) -> Rect {
    Rect::from_min_size(pos2(x.r.x, x.r.y), vec2(x.r.w, x.r.h))
}
