//! Czy źródło i cel każdej operacji są tam, gdzie plan je widzi.
use super::graph::{err, exists, gone};
use crate::{path::*, sys, Issue, Kind, Level, Op, Why};
use px_core::{tr, trf};
use std::path::Path;

/// `same`: źródło i cel to ten sam element. `free`: miejsce celu zwolni inna operacja.
pub(super) fn places(
    ops: &[Op],
    good: &dyn Fn(usize) -> bool,
    same: &dyn Fn(usize) -> bool,
    free: &dyn Fn(usize) -> bool,
    issues: &mut Vec<Issue>,
) {
    for (i, o) in ops.iter().enumerate().filter(|(i, _)| good(*i)) {
        if o.kind != Kind::NewDir && !exists(&o.src) {
            issues.push(missing(i, o, free(i)));
            continue;
        }
        if o.kind.takes() {
            if let Some(w) = protected(&o.src, &[]) {
                let text = format!("{}: {w}", o.src);
                issues.push(err(i, Why::Protected, tr!("Miejsce chronione", "Protected place"), text))
            }
        }
        let Some(t) = o.target() else { continue };
        if let Some(w) = protected(t, &[]) {
            issues.push(err(i, Why::Protected, tr!("Miejsce chronione", "Protected place"), format!("{t}: {w}")))
        }
        if !sys::drive_exists(t.chars().next().unwrap_or('?')) {
            issues.push(err(
                i,
                Why::Drive,
                tr!("Nie ma dysku docelowego", "Target drive is missing"),
                trf!("Dysk {} nie jest podłączony", "Drive {} is not connected", &t[..2]),
            ));
            continue;
        }
        if o.kind == Kind::NewDir {
            if exists(t) && !Path::new(&vp(t)).is_dir() {
                issues.push(err(
                    i,
                    Why::Taken,
                    tr!("Cel już istnieje", "Target already exists"),
                    trf!("{t} jest plikiem", "{t} is a file"),
                ))
            }
            continue;
        }
        if o.src == *t || o.kind == Kind::Copy && same(i) {
            issues.push(Issue {
                level: Level::Warn,
                why: Why::Done,
                op: Some(i),
                title: tr!("Cel taki sam jak źródło", "Target same as source").into(),
                text: trf!("{} zostaje na miejscu", "{} stays in place", o.src),
            });
            continue;
        }
        if exists(t) && !free(i) {
            issues.push(err(
                i,
                Why::Exists,
                tr!("Cel już istnieje", "Target already exists"),
                trf!("{t} już istnieje, nic nie zostanie nadpisane", "{t} already exists, nothing will be overwritten"),
            ))
        }
    }
}
fn missing(i: usize, o: &Op, free: bool) -> Issue {
    if !gone(&o.src) {
        return err(
            i,
            Why::Drive,
            tr!("Nie ma źródła", "Source is missing"),
            trf!("Dysk {} nie odpowiada", "Drive {} does not respond", &o.src[..2]),
        );
    }
    if o.kind == Kind::Delete {
        return Issue {
            level: Level::Warn,
            why: Why::Done,
            op: Some(i),
            title: tr!("Już tego nie ma", "Already gone").into(),
            text: trf!("{} zniknęło wcześniej, nie trzeba usuwać", "{} is gone, there is nothing to delete", o.src),
        };
    }
    // w zwalnianym miejscu stoi jeszcze stare, a nie to, co miało przyjechać
    let here = !free && exists(&o.dst);
    err(
        i,
        if here { Why::Arrived } else { Why::Gone },
        tr!("Nie ma źródła", "Source is missing"),
        if here {
            trf!("{} nie istnieje, a cel już stoi: {}", "{} does not exist, but the target does: {}", o.src, o.dst)
        } else {
            trf!("{} nie istnieje", "{} does not exist", o.src)
        },
    )
}
