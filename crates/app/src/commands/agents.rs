//! Propozycje agentów i ich dostęp.
use crate::commands::*;
use px_plan::Op;

impl App {
    pub(crate) fn toggle_agents(&mut self) {
        self.agents_open = !self.agents_open;
        self.alog = px_agent::log_tail(6)
    }
    pub(crate) fn accept_proposal(&mut self, id: String, pick: Vec<usize>) {
        let Some(p) = self.props.iter().find(|p| p.id == id).cloned() else { return };
        let n = pick.len() as u64;
        let task = p.who.clone();
        let ops: Vec<Op> =
            pick.iter().filter_map(|&i| p.items.get(i)).map(|i| Op { task: task.clone(), ..i.op.clone() }).collect();
        if self.edit_plan(|q| {
            if !task.is_empty() && !q.tasks.iter().any(|t| t.0 == task) {
                q.tasks.push((task.clone(), format!("Agent {task}")))
            }
            for o in ops {
                if let Some(x) = q.ops.iter().find(|x| px_core::norm(&x.src) == px_core::norm(&o.src)) {
                    return Err(format!(
                        "Masz już w planie własną zmianę: {}. Odznacz tę pozycję albo wycofaj swoją.",
                        x.src
                    ));
                }
                q.add(o)?
            }
            Ok(())
        }) {
            px_agent::close(&id, &format!("przyjęte {n} z {}", p.items.len()));
            self.props.retain(|p| p.id != id);
            self.s.plan_open = true;
            self.agents_open = !self.props.is_empty()
        }
    }
    pub(crate) fn reject_proposal(&mut self, id: String) {
        px_agent::close(&id, "odrzucone");
        self.props.retain(|p| p.id != id);
        self.agents_open = !self.props.is_empty()
    }
    pub(crate) fn block_agent(&mut self, who: String) {
        self.acfg = px_agent::config();
        if let Some(i) = self.acfg.blocked.iter().position(|b| *b == who) {
            self.acfg.blocked.remove(i);
        } else {
            self.acfg.blocked.push(who.clone());
            for p in self.props.iter().filter(|p| p.who == who) {
                px_agent::close(&p.id, "odrzucone, agent zablokowany")
            }
            self.props.retain(|p| p.who != who)
        }
        let r = px_agent::set_config(&self.acfg);
        self.err("Agenci", r)
    }
    pub(crate) fn pause_agents(&mut self) {
        self.acfg = px_agent::config();
        self.acfg.paused = !self.acfg.paused;
        let r = px_agent::set_config(&self.acfg);
        self.err("Agenci", r)
    }
}
