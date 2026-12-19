use super::{progress, Event, Request, Settings};
use crate::{config::Config, translate::Translator};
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
) {
    let mut pair = Vec::new();
    let mut loaded = None;
    let mut initialized = false;
    while active() {
        let target = live.model();
        if !initialized || loaded != target {
            initialized = true;
            pair.clear();
            loaded = target;
            if let Some(name) = &loaded {
                progress(tx, false, format!("Cargando {name} · ES ↔ EN"), None);
                // Independent directories and ONNX sessions. Join both before
                // serving requests so a partial failure keeps the other route.
                let load = |direction| Translator::open(env, &cfg.models, name, direction);
                let results = thread::scope(|scope| {
                    let es = scope.spawn(|| load("es-en"));
                    let en = load("en-es");
                    let es = es
                        .join()
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("Error al cargar ES → EN")));
                    [("es-en", es), ("en-es", en)]
                });
                for (direction, result) in results {
                    match result {
                        Ok(model) => pair.push((direction, model)),
                        Err(e) => progress(tx, false, format!("Sin {direction} · {e}"), Some(0.)),
                    }
                }
            }
            let ready = match pair.len() {
                2 => "Ambos sentidos listos",
                1 => "Un sentido disponible",
                _ if loaded.is_some() => "Faltan modelos · se mostrará el original",
                _ => "Solo original",
            };
            progress(tx, false, ready, Some(pair.len() as f64 / 2.));
        }
        let req = match mt.recv_timeout(Duration::from_millis(100)) {
            Ok(request) => request,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if !active() {
            return;
        }
        if loaded != live.model() {
            let _ = tx.send(Event::Fallback(req.id));
            continue;
        }
        if Instant::now() >= req.deadline {
            continue;
        }
        if let Some((direction, model)) = pair.iter_mut().find(|(d, _)| *d == req.direction) {
            progress(tx, false, format!("Traduciendo {direction}"), None);
            let start = Instant::now();
            match model.translate(&req.text) {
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
                _ => {
                    let _ = tx.send(Event::Fallback(req.id));
                    progress(tx, false, "Se conserva el original", Some(0.));
                }
            }
        } else {
            let _ = tx.send(Event::Fallback(req.id));
            progress(
                tx,
                false,
                format!("Falta {} · original", req.direction),
                Some(0.),
            );
        }
    }
}
