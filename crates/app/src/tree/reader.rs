//! Wiersze drzewa dla czytnika ekranu: nazwa, rozmiar, poziom, zaznaczenie i rozwinięcie.
use super::*;
use eframe::egui::{accesskit::Role, Id, Sense, UiBuilder};
use px_core::{fmt_num, fmt_size};

/// `rows` to tylko wiersze widoczne na ekranie. Bez włączonego czytnika kończy się na pierwszym sprawdzeniu.
pub(super) fn describe<'a>(
    ui: &Ui,
    body: Rect,
    vid: u8,
    v: &View,
    current: bool,
    rows: impl Iterator<Item = (&'a Row, Rect)>,
    name: impl Fn(&Row) -> String,
) {
    let (ctx, tree) = (ui.ctx().clone(), id(vid));
    let on = ctx.accesskit_node_builder(tree, |n| {
        n.set_role(Role::Tree);
        n.set_label(tr!("Foldery i pliki", "Folders and files"));
        n.set_multiselectable();
    });
    if on.is_none() {
        return;
    }
    // przy przewijaniu w tym samym miejscu stoi inny wiersz, a to nie jest pomyłka
    ctx.allow_widget_id_changes_in(body);
    let list = Ui::new(
        ctx.clone(),
        tree.with("rows"),
        UiBuilder::new().layer_id(ui.layer_id()).max_rect(body).accessibility_parent(tree),
    );
    for (row, r) in rows {
        let more = row.more > 0;
        let (k, rid) = (row.key, tree.with((row.key, more)));
        let label = if more {
            trf!("pozostałe mniejsze ({})", "smaller items ({})", fmt_num(row.more as u64))
        } else {
            name(row)
        };
        list.interact(r.intersect(body), rid, Sense::hover());
        ctx.accesskit_node_builder(rid, |n| {
            n.set_role(Role::TreeItem);
            n.set_label(format!("{label}, {}", fmt_size(row.size)));
            n.set_level(row.depth as usize + 1);
            n.set_selected(!more && v.sel.contains(&k));
            if row.exp {
                n.set_expanded(row.open)
            }
            n.set_bounds(eframe::egui::accesskit::Rect {
                x0: r.left().into(),
                y0: r.top().into(),
                x1: r.right().into(),
                y1: r.bottom().into(),
            });
        });
        if !more && v.active == Some(k) {
            ctx.accesskit_node_builder(tree, |n| n.set_active_descendant(rid.accesskit_id()));
            if current {
                read_as_current(&ctx, rid)
            }
        }
    }
}
/// Stałe id panelu: `keys()` pyta o fokus, zanim drzewo się narysuje.
pub(crate) fn id(vid: u8) -> Id {
    Id::unique(("tree", vid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{accesskit::Node, Context};

    fn nodes(ctx: &Context, v: &View) -> Vec<Node> {
        let body = r4(0.0, 0.0, 400.0, 200.0);
        let out = ctx.run_ui(Default::default(), |ui| {
            ui.interact(body, id(0), Sense::click_and_drag());
            let rows = v.rows.iter().enumerate().map(|(i, r)| (r, r4(0.0, i as f32 * 20.0, 400.0, 20.0)));
            describe(ui, body, 0, v, true, rows, |r| format!("wiersz {:?}", r.key.1));
        });
        let up = out.platform_output.accesskit_update.clone();
        out.drop_without_applying_deltas();
        up.map_or(vec![], |u| u.nodes.into_iter().map(|n| n.1).collect())
    }
    #[test]
    fn rows_say_what_they_are() {
        let row = |i, more, exp, open| Row {
            key: (0, RKey::Real(i)),
            depth: i as u16,
            mask: 0,
            last: true,
            open,
            exp,
            more,
            frac: 0.0,
            size: 0,
            files: 0,
        };
        let rows =
            vec![row(0, 0, true, true), row(1, 0, true, false), row(2, 0, false, false), row(0, 9, false, false)];
        let one = (0, RKey::Real(1));
        let v = View { rows, sel: [one].into(), active: Some(one), ..Default::default() };
        let ctx = Context::default();
        assert!(nodes(&ctx, &v).is_empty(), "bez czytnika nie powstaje nic");
        ctx.enable_accesskit();
        let all = nodes(&ctx, &v);
        let items: Vec<_> = all.iter().filter(|n| n.role() == Role::TreeItem).collect();
        assert_eq!(items.len(), 4);
        let say = |s: &str| *items.iter().find(|n| n.label().is_some_and(|l| l.starts_with(s))).unwrap();
        let (a, b, c) = (say("wiersz Real(0)"), say("wiersz Real(1)"), say("wiersz Real(2)"));
        assert_eq!((a.is_expanded(), b.is_expanded(), c.is_expanded()), (Some(true), Some(false), None));
        assert_eq!((a.is_selected(), b.is_selected()), (Some(false), Some(true)));
        assert_eq!((a.level(), b.level()), (Some(1), Some(2)));
        let tree = all.iter().find(|n| n.role() == Role::Tree).unwrap();
        assert!(tree.active_descendant().is_some(), "strzałki mają czytać bieżący wiersz");
    }
}
