//! Przeliczenie listy wierszy, gdy zmieniło się drzewo, plan albo rozwinięcia.
use super::*;

pub(super) fn build_rows(a: &App, v: &mut View, vid: u8, roots: &[Key], after: bool, flat: bool) {
    // ---- wiersze ----
    if v.rev != a.rev {
        v.rev = a.rev;
        let cx = Cx { trees: &a.trees, ov: &a.ov, plan: &a.plan };
        v.rows = if flat {
            let hits = a.hits.as_ref().unwrap();
            let total = hits.size.max(1) as f32;
            hits.list
                .iter()
                .filter(|x| x.0 == vid && (a.qmode == 1 || v.sel.contains(&(x.0, RKey::Real(x.1)))))
                .map(|&(d, i)| {
                    let n = cx.tree(d).get(i);
                    Row {
                        key: (d, RKey::Real(i)),
                        depth: 0,
                        mask: 0,
                        last: true,
                        open: false,
                        exp: false,
                        more: 0,
                        frac: n.size as f32 / total,
                        size: n.size,
                        files: n.files as u64,
                    }
                })
                .collect()
        } else {
            flatten(
                &cx,
                roots,
                &Spec {
                    open: &v.open,
                    full: &v.full,
                    sort: v.sort,
                    asc: v.asc,
                    after,
                    now: vid == ST_L,
                    hits: a.hits.as_ref().filter(|_| vid < ST_L),
                },
            )
        };
        if flat {
            match v.sort {
                Sort::Size => {}
                Sort::Files => v.rows.sort_by_key(|r| std::cmp::Reverse(r.files)),
                Sort::Name => v.rows.sort_by_cached_key(|r| cx.path(r.key).to_lowercase()),
            }
            if v.asc {
                v.rows.reverse()
            }
            // Del nie może ruszyć czegoś, czego nie ma na płaskiej liście
            let seen: std::collections::HashSet<Key> = v.rows.iter().map(|r| r.key).collect();
            v.sel.retain(|k| seen.contains(k));
            v.active = v.active.filter(|k| seen.contains(k));
            v.anchor = v.anchor.filter(|k| seen.contains(k));
        }
    }
}
