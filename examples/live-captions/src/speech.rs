use crate::{config::Config, graph, i18n::tr};
use anyhow::Result;
use ort::environment::Environment;
use parakeet_rs::{ExecutionConfig, ParakeetTDT};
use std::{fs, path::Path};

// Use a private view so that different clients may run concurrently, even
// from the same directory. Read-only installs fall back to the verified source. The ORT sessions load external tensors on creation.
fn accelerated(root: &Path) -> Result<tempfile::TempDir> {
    let view = tempfile::tempdir_in(root)?;
    fs::hard_link(root.join("vocab.txt"), view.path().join("vocab.txt"))?;
    for (stem, nodes) in [("encoder-model", 267), ("decoder_joint-model", 3)] {
        let name = format!("{stem}.int8.onnx");
        let data = format!("{name}.data");
        fs::hard_link(root.join(&data), view.path().join(data))?;
        let model = graph::fast_speech(&fs::read(root.join(name))?, nodes)?;
        fs::write(view.path().join(format!("{stem}.onnx")), model)?;
    }
    Ok(view)
}

pub fn load(cfg: &Config, env: &Environment) -> Result<ParakeetTDT> {
    crate::models::check(&cfg.models, "onnx/fluid/")?;
    let root = cfg.models.join("onnx/fluid");
    let count = std::env::var("FLUID_THREADS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(2, |n| n.get().min(6)))
        .clamp(1, 12);
    let threads = |n| {
        ExecutionConfig::new()
            .with_environment(env.clone())
            .with_intra_threads(n)
    };
    let open = |dir: &Path| {
        ParakeetTDT::from_pretrained_with_joint_config(dir, Some(threads(count)), Some(threads(1)))
    };
    if std::env::var_os("FLUID_REFERENCE").is_none() {
        match accelerated(&root).and_then(|view| Ok(open(view.path())?)) {
            Ok(engine) => return Ok(engine),
            Err(e) => eprintln!(
                "Fluid · {} ({e})",
                tr("Using original graph", "Usando el grafo original")
            ),
        }
    }
    Ok(open(&root)?)
}
