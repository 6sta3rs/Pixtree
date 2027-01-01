//! Propozycje agentów i ich dostęp.
use crate::commands::*;
use px_agent::Proposal;
use px_plan::Op;

impl App {
    pub(crate) fn toggle_agents(&mut self) {
        self.agents_open = !self.agents_open;
        self.alog = px_agent::log_tail(6)
    }
    /// Propozycje spoza czatu. Te z czatu widać w rozmowie, która je zrobiła.
    pub(crate) fn outside(&self) -> impl Iterator<Item = &Proposal> {
        let mine = |id: &str| self.notes.iter().flat_map(|n| &n.chat).any(|t| t.proposal == id);
        self.props.iter().filter(move |p| !mine(&p.id))
    }
    pub(crate) fn accept_proposal(&mut self, id: String, pick: Vec<usize>) {
        let Some(p) = self.props.iter().find(|p| p.id == id).cloned() else { return };
        let task = p.who.clone();
        let same = |x: &Op, o: &Op| px_core::norm(&x.src) == px_core::norm(&o.src);
        let picked: Vec<_> = pick.iter().filter_map(|&i| p.items.get(i)).collect();
        // odznaczone przeniesienie miało coś uratować przed usunięciem z tej samej propozycji, chyba że robi to już plan
        let saved = |o: &Op| self.plan.ops.iter().any(|x| !matches!(x.kind, Kind::Delete | Kind::NewDir) && same(x, o));
        let all = p.items.iter().filter(|i| picked.contains(i) || !saved(&i.op));
        let plan = |ops: Vec<Op>| px_plan::Plan { ops, tasks: vec![] };
        let mut new = plan(picked.iter().map(|i| i.op.clone()).collect());
        let gone = new.settle(&plan(all.map(|i| i.op.clone()).collect()));
        // tych usunięć nigdy nie było w planie, więc Ctrl+Z by ich nie przywróciło
        let left_out = match &gone[..] {
            [] => None,
            [o] => Some(trf!("Nie dodałem usunięcia: {}", "Delete not added: {}", crate::panels::leaf(&o.src))),
            v => Some(trf!("Nie dodałem usunięć: {}", "Deletes not added: {}", v.len())),
        };
        let tell = |a: &mut App| {
            if let Some(l) = &left_out {
                let t = tr!(
                    "Czeka na zmianę, której nie zaznaczyłeś. Zaznacz obie.",
                    "It waits for a change you did not select. Select both."
                );
                a.note(l, t, false)
            }
        };
        let had = self.undo.len();
        if new.ops.is_empty() {
            // Ctrl+Z ma cofnąć ten krok, który nic nie zmienił, a nie coś wcześniejszego
            self.undo.push(Und::Plan(self.plan.clone()));
            return tell(self);
        }
        let n = new.ops.len() as u64;
        let size = picked.iter().filter(|i| new.ops.contains(&i.op)).map(|i| i.size).sum();
        let ops: Vec<Op> = new.ops.into_iter().map(|o| Op { task: task.clone(), ..o }).collect();
        let mut replaced = vec![];
        if self.edit_plan(|q| {
            if !task.is_empty() && !q.tasks.iter().any(|t| t.0 == task) {
                q.tasks.push((task.clone(), format!("Agent {task}")))
            }
            // przyjęcie propozycji to decyzja użytkownika: zastępuje jego zmianę na tej samej ścieżce (Ctrl+Z ją przywraca)
            for o in ops {
                if let Some(x) = q
                    .ops
                    .iter()
                    .find(|x| px_core::norm(&x.src) == px_core::norm(&o.src) && (x.kind, &x.dst) != (o.kind, &o.dst))
                {
                    replaced.push(x.src.clone())
                }
                q.add(o)?
            }
            Ok(())
        }) {
            if let Some(first) = replaced.first() {
                let name = first.rsplit('\\').next().unwrap_or(first).to_string();
                self.note(
                    &if replaced.len() == 1 {
                        trf!("Zastąpiono Twoją zmianę: {name}", "Replaced your change: {name}")
                    } else {
                        trf!("Zastąpiono {} Twoich zmian", "Replaced {} of your changes", replaced.len())
                    },
                    tr!("Ctrl+Z przywraca poprzedni plan.", "Ctrl+Z restores the previous plan."),
                    false,
                );
            }
            tell(self);
            if self.undo.len() == had {
                self.undo.push(Und::Plan(self.plan.clone()))
            }
            px_agent::close(&id, &trf!("przyjęte {n} z {}", "accepted {n} of {}", p.items.len()));
            self.props.retain(|p| p.id != id);
            self.chat_added(&id, n, size);
            self.s.plan_open = true;
            self.agents_open &= self.outside().count() > 0
        }
    }
    pub(crate) fn reject_proposal(&mut self, id: String) {
        px_agent::close(&id, tr!("odrzucone", "rejected"));
        self.props.retain(|p| p.id != id);
        self.agents_open &= self.outside().count() > 0
    }
    pub(crate) fn block_agent(&mut self, who: String) {
        self.acfg = px_agent::config();
        if let Some(i) = self.acfg.blocked.iter().position(|b| px_agent::same_agent(b, &who)) {
            self.acfg.blocked.remove(i);
        } else {
            self.acfg.blocked.push(who.clone());
            for p in self.props.iter().filter(|p| px_agent::same_agent(&p.who, &who)) {
                px_agent::close(&p.id, tr!("odrzucone, agent zablokowany", "rejected, agent blocked"))
            }
            self.props.retain(|p| !px_agent::same_agent(&p.who, &who))
        }
        let r = px_agent::set_config(&self.acfg);
        self.err(tr!("Agenci", "Agents"), r)
    }
    pub(crate) fn pause_agents(&mut self) {
        self.acfg = px_agent::config();
        self.acfg.paused = !self.acfg.paused;
        let r = px_agent::set_config(&self.acfg);
        self.err(tr!("Agenci", "Agents"), r)
    }
}
