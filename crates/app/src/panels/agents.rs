//! Panel z propozycjami agentów.
use crate::pages;
use crate::{commands::*, icons::Ic, state::*, widgets::*};
use eframe::egui::{self, Color32, Rect, Sense, StrokeKind, Ui};
use pages::scroll;
use px_core::fmt_size;

/// Agent, który się nie przedstawił, nazywa się w bieżącym języku.
pub(crate) fn agent_name(who: &str) -> &str {
    if px_agent::same_agent(who, px_agent::unknown_agent()) {
        px_agent::unknown_agent()
    } else {
        who
    }
}
pub fn agents(a: &mut App, ui: &Ui, area: Rect) {
    let ctx = ui.ctx().clone();
    let (prop, count) = (a.outside().next().cloned(), a.outside().count());
    let n = prop.as_ref().map_or(0, |p| p.items.len().min(((area.height() - 330.0) / 42.0).clamp(2.0, 8.0) as usize));
    let log: Vec<_> = a.alog.iter().rev().take(5).cloned().collect();
    let red = if prop.as_ref().is_some_and(|p| super::deleted(p.items.iter()).0 > 0) { 17.0 } else { 0.0 };
    let h = 34.0
        + if prop.is_some() { 30.0 + n as f32 * 42.0 + 80.0 + red } else { 34.0 }
        + 34.0
        + log.len().max(1) as f32 * 19.0
        + 44.0;
    let w0 = 468.0;
    let r = r4(area.right() - w0 - 12.0, (area.top() + 14.0).min(area.bottom() - h).max(96.0), w0, h);
    egui::Area::new(egui::Id::unique("agenci")).order(egui::Order::Middle).fixed_pos(r.min).constrain(false).show(
        &ctx,
        |ui| {
            ui.allocate_space(r.size());
            ui.interact(r, ui.scope_id().with("bg"), Sense::CLICK | Sense::DRAG);
            let p = ui.painter().clone();
            p.add(
                egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) }
                    .as_shape(r, 3.0),
            );
            boxed(&p, r, CARD, EDGE2);
            let (x, e) = (r.left() + 12.0, r.right() - 12.0);
            ic(&p, Ic::Agent, x + 7.0, r.top() + 18.0, WH, 1.0);
            let mut y = r.top() + 18.0;
            if cross(ui, e - 4.0, y, "agenci", tr!("Zamknij panel agentów", "Close the agents panel")) {
                a.agents_open = false
            }
            if let Some(q) = prop {
                let c = q.items.len() as u64;
                tb(
                    &p,
                    x + 24.0,
                    y,
                    &elide(
                        &trf!(
                            "{} proponuje {c} {}",
                            "{} proposes {c} {}",
                            agent_name(&q.who),
                            trn!(c, "zmianę", "zmiany", "zmian"; "change", "changes")
                        ),
                        12.0,
                        300.0,
                    ),
                    WH,
                    12.0,
                );
                tr(
                    &p,
                    e - 18.0,
                    y,
                    &if count > 1 { trf!("1 z {count}", "1 of {count}") } else { when(q.when) },
                    DIM,
                    11.0,
                );
                y += 25.0;
                tm(&p, x, y, &trf!("„{}”", "“{}”", q.reason), TX, 12.0, e - x);
                y += 17.0;
                line(&p, r.left() + 1.0, y, w0 - 2.0);
                y += 18.0;
                let z = r4(x - 4.0, y - 14.0, e - x + 8.0, n as f32 * 42.0);
                let off = scroll(a, ui, z, "prop", q.items.len() as f32 * 42.0);
                let end = z.bottom() + 14.0;
                let top = y;
                let e0 = e;
                let e = if q.items.len() > n { e - 8.0 } else { e };
                let pick = a.picks.entry(q.id.clone()).or_insert_with(|| (0..q.items.len()).collect());
                let all = p.clone();
                let p = p.with_clip_rect(z);
                for (i, it) in q.items.iter().enumerate().skip((off / 42.0) as usize).take(n + 1) {
                    let mut y = top + i as f32 * 42.0 - off;
                    let re = ui.interact(
                        r4(x, y - 11.0, e - x, 40.0).intersect(z),
                        ui.scope_id().with(("it", i)),
                        Sense::click(),
                    );
                    re.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::CheckBox, true, pick.contains(&i), &it.op.src)
                    });
                    if re.clicked() && !pick.remove(&i) {
                        pick.insert(i);
                    }
                    check(&p, x, y, pick.contains(&i));
                    let (k, c) = super::look(it.op.kind);
                    ic(&p, k, x + 28.0, y, c, 1.0);
                    t(&p, x + 44.0, y, &tail(&short(&it.op.src), 44), c, 12.0);
                    if it.size > 0 {
                        tr(&p, e, y, &fmt_size(it.size), WH, 12.0);
                    }
                    tm(
                        &p,
                        x + 44.0,
                        y + 16.0,
                        &if it.op.dst.is_empty() {
                            it.why.clone()
                        } else {
                            format!("→ {}  {}", tail(&short(&it.op.dst), 40), it.why)
                        },
                        DIM,
                        11.0,
                        e - x - 50.0,
                    );
                    re.on_hover_text(format!("{}\n{}", it.op.src, it.op.dst));
                    y += 42.0;
                    let _ = y;
                }
                let (p, e) = (all, e0);
                y = end;
                let sum: u64 = q.items.iter().enumerate().filter(|(i, _)| pick.contains(i)).map(|x| x.1.size).sum();
                tm(
                    &p,
                    x,
                    y,
                    &trf!(
                        "Zaznaczone {} z {c}, {}. Dysk bez zmian do wykonania planu.",
                        "{} of {c} selected, {}. Nothing changes until the plan runs.",
                        pick.len(),
                        fmt_size(sum)
                    ),
                    TX,
                    11.0,
                    e - x,
                );
                // tylko zaznaczone, bo tylko one trafią do planu
                let del = super::deleted(q.items.iter().enumerate().filter(|(i, _)| pick.contains(i)).map(|x| x.1));
                super::to_delete(&p, x, y + 17.0, del);
                y += 16.0 + red;
                let mut v: Vec<usize> = pick.iter().copied().collect();
                v.sort();
                if button(
                    ui,
                    r4(x, y, 200.0, 26.0),
                    tr!("Dodaj do planu", "Add to plan"),
                    Some(Ic::Check),
                    if v.is_empty() { St::Off } else { St::Primary },
                ) {
                    a.cmds.push(Cmd::Accept(q.id.clone(), v))
                }
                if button(ui, r4(x + 208.0, y, 100.0, 26.0), tr!("Odrzuć", "Reject"), None, St::Plain) {
                    a.cmds.push(Cmd::Reject(q.id.clone()))
                }
                if button(
                    ui,
                    r4(x + 316.0, y, e - x - 316.0, 26.0),
                    tr!("Zablokuj", "Block"),
                    Some(Ic::Lock),
                    St::Plain,
                ) {
                    a.cmds.push(Cmd::Block(q.who.clone()))
                }
                y += 40.0;
            } else {
                tb(&p, x + 24.0, y, tr!("Agenci", "Agents"), WH, 12.0);
                t(
                    &p,
                    x,
                    y + 28.0,
                    tr!(
                        "Nie ma propozycji. Agent może szukać i proponować, nie usuwać.",
                        "No proposals. An agent can search and propose, not delete."
                    ),
                    DIM,
                    11.0,
                );
                y += 46.0;
            }
            line(&p, r.left() + 1.0, y, w0 - 2.0);
            y += 18.0;
            tb(&p, x, y, tr!("Co robił agent", "What the agent did"), WH, 12.0);
            y += 22.0;
            if log.is_empty() {
                t(&p, x, y, tr!("Jeszcze nic.", "Nothing yet."), DIM, 12.0);
                y += 19.0
            }
            for l in log {
                t(&p, x, y, &when(l.when), DIM, 11.0);
                tm(
                    &p,
                    x + 108.0,
                    y,
                    &format!("{}: {}", agent_name(&l.who), l.text),
                    if l.error { RM } else { TX },
                    11.0,
                    e - x - 108.0,
                );
                y += 19.0
            }
            let acc = match a.acfg.access {
                px_agent::Access::PlanAndSearch => tr!("szukanie i plan", "search and plan"),
                px_agent::Access::SearchOnly => tr!("tylko szukanie", "search only"),
                px_agent::Access::Off => tr!("wyłączone", "off"),
            };
            t(&p, x, r.bottom() - 20.0, &trf!("Dostęp: {acc}", "Access: {acc}"), DIM, 11.0);
            if button(
                ui,
                r4(e - 230.0, r.bottom() - 32.0, 110.0, 24.0),
                if a.acfg.paused { tr!("Wznów", "Resume") } else { tr!("Wstrzymaj", "Pause") },
                Some(if a.acfg.paused { Ic::Move } else { Ic::Pause }),
                St::Plain,
            ) {
                a.cmds.push(Cmd::PauseAgents)
            }
            if button(
                ui,
                r4(e - 112.0, r.bottom() - 32.0, 112.0, 24.0),
                tr!("Ustawienia", "Settings"),
                Some(Ic::Gear),
                St::Plain,
            ) {
                a.cmds.push(Cmd::Settings(5))
            }
        },
    );
    let _ = StrokeKind::Inside;
}
