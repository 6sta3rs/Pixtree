//! Taśma: kawałki wchodzą po kolei, robi je osiem wątków, a wyniki wychodzą w tej samej kolejności.
use crate::{
    run::{calm, slot, Fail, Res, FILES},
    Exec,
};
use std::sync::{
    mpsc::{sync_channel, Receiver, SyncSender},
    Mutex,
};
use std::thread;

/// `feed` podaje kawałki, `work` przerabia każdy na dowolnym wątku, `take` dostaje wyniki po kolei (None: koniec).
/// Na taśmie jest najwyżej `long` kawałków, więc pamięć nie rośnie z rozmiarem danych.
/// Miejsce na pracę z plikiem trzyma tylko `work`, a on na nikogo nie czeka, więc dwie taśmy nie zablokują się nawzajem.
pub(super) fn belt<A: Send, B: Send, F: Send, R>(
    long: usize,
    p: &Exec,
    feed: impl FnOnce(&mut dyn FnMut(A) -> Res<()>) -> Res<F> + Send,
    work: impl Fn(A) -> Res<B> + Sync,
    take: impl FnOnce(&mut dyn FnMut() -> Option<Res<B>>) -> Res<R>,
) -> Res<(F, R)> {
    let (jobs, todo) = sync_channel::<(A, SyncSender<Res<B>>)>(long);
    let (line, done) = sync_channel::<Receiver<Res<B>>>(long);
    let todo = Mutex::new(todo);
    thread::scope(|s| {
        for _ in 0..FILES {
            s.spawn(|| loop {
                let next = todo.lock().unwrap_or_else(|e| e.into_inner()).recv();
                let Ok((a, tx)) = next else { break };
                let _ = tx.send(calm(|| {
                    let _one = slot(p)?;
                    work(a)
                }));
            });
        }
        let fed = s.spawn(move || {
            calm(|| {
                feed(&mut |a| {
                    let (tx, rx) = sync_channel(1);
                    // odbiorca skończył wcześniej, bo trafił na błąd
                    line.send(rx).map_err(|_| Fail::Stopped)?;
                    jobs.send((a, tx)).map_err(|_| Fail::Stopped)
                })
            })
        });
        let r = calm(|| take(&mut || Some(done.recv().ok()?.recv().unwrap_or(Err(Fail::Stopped)))));
        drop(done);
        match (fed.join().unwrap_or(Err(Fail::Stopped)), r) {
            // urwane podawanie jest przyczyną, a niepełny wynik skutkiem; „zatrzymane” bywa skutkiem błędu po drugiej stronie
            (Err(f @ Fail::Msg(..)), _) | (_, Err(f)) | (Err(f), _) => Err(f),
            (Ok(f), Ok(r)) => Ok((f, r)),
        }
    })
}
