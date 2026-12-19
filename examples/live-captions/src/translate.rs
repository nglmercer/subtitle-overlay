use crate::{
    graph::{self, Config},
    i18n::tr,
};
use anyhow::{ensure, Context, Result};
use ort::{
    environment::Environment,
    session::Session,
    value::{Tensor, TensorRef},
};
use sentencepiece_rs::SentencePieceProcessor;
use std::{collections::HashMap, fs, path::Path};

pub fn runtime() -> Result<Environment> {
    // ort allows one environment per process, even after the last session ends.
    // Keep a strong handle between captures and allow retry after a load error.
    static ENV: std::sync::Mutex<Option<Environment>> = std::sync::Mutex::new(None);
    let mut shared = ENV.lock().map_err(|_| {
        anyhow::anyhow!(tr(
            "Could not initialize ONNX Runtime",
            "Fallo al inicializar ONNX Runtime"
        ))
    })?;
    if let Some(env) = shared.as_ref() {
        return Ok(env.clone());
    }
    let local = crate::config::data().join("libonnxruntime.so");
    let path = std::env::var_os("ORT_DYLIB_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            if local.is_file() {
                local
            } else {
                "libonnxruntime.so".into()
            }
        });
    let env = ort::init_from(&path)
        .with_context(|| {
            format!(
                "{} {}. {}",
                tr("Could not open", "No se pudo abrir"),
                path.display(),
                tr("Set ORT_DYLIB_PATH.", "Configura ORT_DYLIB_PATH.")
            )
        })?
        .build()?;
    *shared = Some(env.clone());
    Ok(env)
}
pub fn session(env: &Environment, path: &Path) -> Result<Session> {
    Ok(Session::builder(env)?
        .with_intra_threads(2)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .commit_from_file(path)?)
}
pub struct Translator {
    cfg: Config,
    encoder: Session,
    decoder: Session,
    source: SentencePieceProcessor,
    target: SentencePieceProcessor,
    vocab: HashMap<String, i64>,
    pieces: Vec<String>,
    prefix: Option<i64>,
    positions: Vec<f32>,
}
impl Translator {
    pub fn open(env: &Environment, root: &Path, model: &str, route: &str) -> Result<Self> {
        let dir = root.join("hf").join(format!("{model}-{route}"));
        crate::models::check(root, &format!("hf/{model}-{route}/"))?;
        graph::export(&dir)?;
        let cfg: Config = serde_json::from_slice(&fs::read(dir.join("config.json"))?)?;
        ensure!(
            matches!(cfg.d_model, 512 | 1024) && (1..100000).contains(&cfg.vocab_size),
            tr(
                "Invalid model dimensions",
                "Dimensiones del modelo no válidas"
            )
        );
        let vocab: HashMap<String, i64> =
            serde_json::from_slice(&fs::read(dir.join("vocab.json"))?)?;
        let mut pieces = vec![String::new(); cfg.vocab_size as usize];
        for (s, id) in &vocab {
            *pieces.get_mut(*id as usize).context(tr(
                "Vocabulary index out of range",
                "Índice de vocabulario fuera de rango",
            ))? = s.to_owned();
        }
        let prefix = (model == "base").then(|| {
            vocab
                .get(if route == "es-en" {
                    ">>eng<<"
                } else {
                    ">>spa<<"
                })
                .copied()
                .unwrap_or(vocab["<unk>"])
        });
        let mut positions = vec![];
        let d = cfg.d_model as usize;
        for pos in 0..132 {
            for i in 0..d {
                let angle = pos as f64 / 10000f64.powf((i % (d / 2)) as f64 * 2. / d as f64);
                positions.push(if i < d / 2 { angle.sin() } else { angle.cos() } as f32);
            }
        }
        Ok(Self {
            encoder: session(env, &dir.join("encoder.onnx"))?,
            decoder: session(env, &dir.join("decoder.onnx"))?,
            source: SentencePieceProcessor::open(dir.join("source.spm"))?,
            target: SentencePieceProcessor::open(dir.join("target.spm"))?,
            cfg,
            vocab,
            pieces,
            prefix,
            positions,
        })
    }
    pub fn translate(&mut self, text: &str) -> Result<String> {
        let tokens = self.source.encode(text)?;
        let mut rest = &tokens[..];
        let mut result = Vec::new();
        while !rest.is_empty() {
            let end = if rest.len() <= 96 {
                rest.len()
            } else {
                (48..=96)
                    .rev()
                    .find(|&i| rest[i].starts_with('▁'))
                    .unwrap_or(96)
            };
            let mut ids = Vec::from_iter(self.prefix);
            for t in &rest[..end] {
                ids.push(*self.vocab.get(t).unwrap_or(&self.vocab["<unk>"]));
            }
            ids.push(self.cfg.eos_token_id);
            rest = &rest[end..];
            let d = self.cfg.d_model as usize;
            let size = ids.len();
            let positions = |n| TensorRef::from_array_view(([n, d], &self.positions[..n * d]));
            let enc = self.encoder.run(ort::inputs![
                Tensor::from_array(([size], ids))?,
                positions(size)?
            ])?;
            let (_, memory) = enc[0].try_extract_tensor::<f32>()?;
            let eos = self.cfg.eos_token_id;
            let slots = self.cfg.decoder_layers * 2;
            let mut beams = vec![(
                vec![self.cfg.decoder_start_token_id],
                0f32,
                Vec::<f32>::new(),
            )];
            for step in 0..128 {
                // Keep completed beams in the pool, without sending them back to ORT.
                let mut pool = Vec::new();
                let mut active = Vec::new();
                for beam in beams {
                    if beam.0.last() == Some(&eos) {
                        pool.push((beam.0, beam.1, None));
                    } else {
                        active.push(beam);
                    }
                }
                let batch = active.len();
                let ids = active.iter().map(|b| b.0[step]).collect::<Vec<_>>();
                let width = slots * d;
                let mut past = Vec::with_capacity(batch * step * width);
                for beam in &active {
                    past.extend_from_slice(&beam.2);
                }
                let scores = self.decoder.run(ort::inputs![
                    Tensor::from_array(([batch], ids))?,
                    TensorRef::from_array_view((
                        [1, d],
                        &self.positions[step * d..(step + 1) * d]
                    ))?,
                    TensorRef::from_array_view(([size, slots, d], memory))?,
                    TensorRef::from_array_view(([batch, step, slots, d], past.as_slice()))?
                ])?;
                let logits = scores[0].try_extract_tensor::<f32>()?.1;
                let current = scores[1].try_extract_tensor::<f32>()?.1;
                for (row, (output, score, _)) in active.into_iter().enumerate() {
                    let v = self.cfg.vocab_size as usize;
                    let logits = &logits[row * v..(row + 1) * v];
                    let n = output.len();
                    let mut top = [(0, f32::NEG_INFINITY); 2];
                    for (i, &v) in logits.iter().enumerate() {
                        if v <= top[1].1 || i as i64 == self.cfg.decoder_start_token_id {
                            continue;
                        }
                        if n >= 3
                            && output
                                .windows(3)
                                .any(|w| w[..2] == output[n - 2..] && w[2] == i as i64)
                        {
                            continue;
                        }
                        if v > top[0].1 {
                            top[1] = top[0];
                            top[0] = (i, v)
                        } else {
                            top[1] = (i, v)
                        }
                    }
                    let max = top[0].1;
                    let z = logits.iter().map(|x| (x - max).exp()).sum::<f32>().ln();
                    for (id, v) in top {
                        let mut seq = output.clone();
                        seq.push(id as i64);
                        pool.push((seq, score + (v - max) - z, Some(row)));
                    }
                }
                pool.sort_by(|a, b| (b.1 / b.0.len() as f32).total_cmp(&(a.1 / a.0.len() as f32)));
                pool.truncate(2);
                // Only the surviving, unfinished candidates need a KV history.
                beams = pool
                    .into_iter()
                    .map(|(seq, score, row)| {
                        let mut cache = Vec::new();
                        if let Some(row) = row.filter(|_| seq.last() != Some(&eos)) {
                            cache.reserve_exact((step + 1) * width);
                            cache.extend_from_slice(
                                &past[row * step * width..(row + 1) * step * width],
                            );
                            cache.extend_from_slice(&current[row * width..(row + 1) * width]);
                        }
                        (seq, score, cache)
                    })
                    .collect();
                if beams.iter().all(|b| b.0.last() == Some(&eos)) {
                    break;
                }
            }
            let (best, _, _) = beams
                .into_iter()
                .find(|b| b.0.last() == Some(&eos))
                .context(tr(
                    "Translation length limit reached",
                    "Límite de longitud de traducción alcanzado",
                ))?;
            let decoded = best[1..best.len() - 1]
                .iter()
                .map(|&i| self.pieces[i as usize].as_str())
                .collect::<Vec<_>>();
            result.push(self.target.decode(&decoded)?);
        }
        Ok(result.join(" "))
    }
}
