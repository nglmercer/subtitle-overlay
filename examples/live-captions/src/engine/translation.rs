use super::{progress, Event, Request, Settings};
use crate::{config::Config, i18n::tr, translate::Translator};
use ort::environment::Environment;
use std::{
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

pub(super) fn serve(
    env: &Environment,
    cfg: &Config,
    live: &Settings,
    tx: &Sender<Event>,
    mt: Receiver<Request>,
    active: impl Fn() -> bool,
    cached: &mut super::warm::Pair,
) {
    let mut hymt = None;
    let pair = &mut cached.models;
    let mut loaded = cached.loaded.take();
    let mut initialized = !pair.is_empty();
    if initialized && loaded == live.model() {
        let _ = tx.send(Event::Models {
            enabled: true,
            count: pair.len(),
        });
    }
    while active() {
        let target = live.model();
        if !initialized || loaded != target {
            initialized = true;
            pair.clear();
            hymt = None;
            cached.revision = None;
            loaded = target;
            if loaded.is_some() && cfg.translation.hymt() {
                progress(
                    tx,
                    false,
                    format!("{} HY-MT", tr("Loading", "Cargando")),
                    None,
                );
                match crate::hymt::Translator::open(cfg, &active) {
                    Ok(server) => hymt = Some(server),
                    Err(e) => {
                        let _ = tx.send(Event::Models {
                            enabled: true,
                            count: 0,
                        });
                        progress(tx, false, format!("HY-MT · {e:#}"), Some(0.));
                        continue;
                    }
                }
            } else if let Some(name) = &loaded {
                progress(
                    tx,
                    false,
                    format!("{} {name} · ES ↔ EN", tr("Loading", "Cargando")),
                    None,
                );
                // Independent directories and ONNX sessions. Join both before
                // serving requests so a partial failure keeps the other route.
                let load = |direction| Translator::open(env, &cfg.models, name, direction);
                let results = thread::scope(|scope| {
                    let es = scope.spawn(|| load("es-en"));
                    let en = load("en-es");
                    let es = es.join().unwrap_or_else(|_| {
                        Err(anyhow::anyhow!(tr(
                            "Could not load ES → EN",
                            "Error al cargar ES → EN"
                        )))
                    });
                    [("es-en", es), ("en-es", en)]
                });
                for (direction, result) in results {
                    match result {
                        Ok(model) => pair.push((direction, model)),
                        Err(e) => progress(tx, false, format!("{direction} · {e}"), Some(0.)),
                    }
                }
                cached.revision = crate::models::Revision::of(&cfg.models, &format!("hf/{name}-"));
            }
            if loaded != live.model() {
                continue;
            }
            let _ = tx.send(Event::Models {
                enabled: loaded.is_some(),
                count: if hymt.is_some() {
                    if cfg.translation.target_lang == "auto" {
                        2
                    } else {
                        1
                    }
                } else {
                    pair.len()
                },
            });
        }
        let req = match mt.recv_timeout(Duration::from_millis(100)) {
            Ok(request) => request,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if !active() {
            break;
        }
        if loaded != live.model() {
            let _ = tx.send(Event::Fallback(req.id));
            continue;
        }
        if Instant::now() >= req.deadline {
            let _ = tx.send(Event::Fallback(req.id));
            continue;
        }
        let direction = req.direction;
        let marian = pair.iter_mut().find(|(d, _)| *d == direction);
        progress(
            tx,
            false,
            format!("{} {direction}", tr("Translating", "Traduciendo")),
            None,
        );
        let start = Instant::now();
        let result = if let Some(server) = &mut hymt {
            server.set_direction(direction);
            server.translate(&req.text)
        } else if let Some((_, model)) = marian {
            model.translate(&req.text)
        } else {
            let _ = tx.send(Event::Fallback(req.id));
            progress(
                tx,
                false,
                format!(
                    "{} · {}",
                    req.direction,
                    tr("Unavailable · original", "No disponible · original")
                ),
                Some(0.),
            );
            continue;
        };
        match result {
            Ok(t)
                if !t.trim().is_empty()
                    && Instant::now() < req.deadline
                    && live.model() == loaded =>
            {
                let _ = tx.send(Event::Translated(req.id, t));
                progress(
                    tx,
                    false,
                    format!("{direction} · {} ms", start.elapsed().as_millis()),
                    Some(1.),
                );
            }
            Err(e) if hymt.is_some() => {
                let _ = tx.send(Event::Fallback(req.id));
                progress(tx, false, format!("{e:#}"), Some(0.));
            }
            _ => {
                let _ = tx.send(Event::Fallback(req.id));
                progress(
                    tx,
                    false,
                    tr("Showing original", "Se conserva el original"),
                    Some(0.),
                );
            }
        }
    }
    cached.loaded = loaded;
}
