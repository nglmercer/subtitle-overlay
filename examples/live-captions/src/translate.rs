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
    let builder = if let Some(path) = std::env::var_os("ORT_DYLIB_PATH") {
        ort::init_from(path).map_err(|_| {
            anyhow::anyhow!(tr(
                "Cannot load ONNX Runtime. Check ORT_DYLIB_PATH.",
                "No se pudo cargar ONNX Runtime. Revisa ORT_DYLIB_PATH."
            ))
        })?
    } else {
        let local = crate::config::data().join(crate::models::RUNTIME);
        std::iter::once(local)
            .chain(crate::models::bundled_runtime())
            .filter(|path| crate::models::valid_runtime(path))
            .find_map(|path| ort::init_from(path).ok())
            .or_else(|| ort::init_from(crate::models::RUNTIME).ok())
            .context(tr(
                "ONNX Runtime not found. Run: live-captions prepare",
                "No se encontró ONNX Runtime. Ejecuta: live-captions prepare",
            ))?
    };
    let env = builder.build()?;
    *shared = Some(env.clone());
    Ok(env)
}
#[derive(Clone, Copy)]
pub struct OrtOptions {
    pub threads: usize,
    pub prepack: bool,
    pub spin: bool,
    pub pattern: bool,
}

impl Default for OrtOptions {
    fn default() -> Self {
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(4));
        Self {
            threads,
            prepack: true,
            spin: true,
            pattern: true,
        }
    }
}

impl OrtOptions {
    pub fn session(self, env: &Environment, path: &Path) -> Result<Session> {
        Ok(Session::builder(env)?
            .with_intra_threads(self.threads)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .with_prepacking(self.prepack)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .with_intra_op_spinning(self.spin)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .with_memory_pattern(self.pattern)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .commit_from_file(path)?)
    }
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
    positions: &'static [f32],
}

// Shared by every route of the same width. Preserve the original division
// and the two sin/cos halves of the Marian position embedding.
fn positions(d: usize) -> &'static [f32] {
    use std::sync::OnceLock;
    static SMALL: OnceLock<Vec<f32>> = OnceLock::new();
    static LARGE: OnceLock<Vec<f32>> = OnceLock::new();
    let cache = if d == 512 { &SMALL } else { &LARGE };
    cache.get_or_init(|| {
        let divisors: Vec<_> = (0..d / 2)
            .map(|i| 10000f64.powf(i as f64 * 2. / d as f64))
            .collect();
        let mut out = Vec::with_capacity(128 * d);
        for pos in 0..128 {
            out.extend(divisors.iter().map(|n| (pos as f64 / n).sin() as f32));
            out.extend(divisors.iter().map(|n| (pos as f64 / n).cos() as f32));
        }
        out
    })
}
impl Translator {
    pub fn open(env: &Environment, root: &Path, model: &str, route: &str) -> Result<Self> {
        let mut options = OrtOptions::default();
        if model == "tiny" {
            options.threads = options.threads.min(3);
        }
        if let Some(n) = std::env::var("CAPTIONS_MT_THREADS")
            .ok()
            .and_then(|n| n.parse::<usize>().ok())
        {
            options.threads = n.clamp(1, 12);
        }
        Self::open_with(env, root, model, route, options)
    }
    pub fn open_with(
        env: &Environment,
        root: &Path,
        model: &str,
        route: &str,
        options: OrtOptions,
    ) -> Result<Self> {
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
        let positions = positions(cfg.d_model as usize);
        // Tokenizers can be parsed while ORT packs its weights. Keep the
        // two large sessions sequential to avoid doubling peak allocation.
        let (encoder, decoder, source, target) = std::thread::scope(|scope| -> Result<_> {
            let tokens = scope.spawn(|| -> Result<_> {
                Ok((
                    SentencePieceProcessor::open(dir.join("source.spm"))?,
                    SentencePieceProcessor::open(dir.join("target.spm"))?,
                ))
            });
            let encoder = options.session(env, &dir.join("encoder.onnx"))?;
            let decoder = options.session(env, &dir.join("decoder.onnx"))?;
            let (source, target) = tokens.join().map_err(|_| {
                anyhow::anyhow!(tr(
                    "Tokenizer failed to load",
                    "No se pudo cargar el tokenizador"
                ))
            })??;
            Ok((encoder, decoder, source, target))
        })?;
        Ok(Self {
            encoder,
            decoder,
            source,
            target,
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
        let unknown = self.vocab["<unk>"];
        while !rest.is_empty() {
            let end = if rest.len() <= 96 {
                rest.len()
            } else {
                (48..=96)
                    .rev()
                    .find(|&i| rest[i].starts_with('▁'))
                    .unwrap_or(96)
            };
            let mut ids = Vec::with_capacity(end + 2);
            ids.extend(self.prefix);
            for t in &rest[..end] {
                ids.push(*self.vocab.get(t).unwrap_or(&unknown));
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
            let memory = TensorRef::from_array_view(([size, slots, d], memory))?;
            let mut search = Search::new(self.cfg.decoder_start_token_id, eos);
            for step in 0..128 {
                let mut ids = [0; 2];
                let batch = search.input_ids(&mut ids);
                let scores = self.decoder.run(ort::inputs![
                    TensorRef::from_array_view(([batch], &ids[..batch]))?,
                    TensorRef::from_array_view((
                        [1, d],
                        &self.positions[step * d..(step + 1) * d]
                    ))?,
                    memory.view(),
                    TensorRef::from_array_view(([batch, step, slots, d], search.past.as_slice()))?
                ])?;
                let logits = scores[0].try_extract_tensor::<f32>()?.1;
                let current = scores[1].try_extract_tensor::<f32>()?.1;
                if search.advance(logits, current, slots * d) {
                    break;
                }
            }
            let best = search
                .beams
                .into_iter()
                .find(|beam| beam.tokens.last() == Some(&eos))
                .context(tr(
                    "Translation length limit reached",
                    "Límite de longitud de traducción alcanzado",
                ))?
                .tokens;
            let decoded = best[1..best.len() - 1]
                .iter()
                .map(|&i| self.pieces[i as usize].as_str())
                .collect::<Vec<_>>();
            result.push(self.target.decode(&decoded)?);
        }
        Ok(result.join(" "))
    }
}

#[derive(Default)]
struct Beam {
    tokens: Vec<i64>,
    score: f32,
}

struct Candidate {
    parent: usize,
    score: f32,
    // Decoder row and token to append. Completed beams do not consume a row.
    extension: Option<(usize, i64)>,
}

struct Search {
    start: i64,
    eos: i64,
    beams: Vec<Beam>,
    next: Vec<Beam>,
    pool: Vec<Candidate>,
    // Packed [active beams, prefix length, slots * d], ready to pass to ORT.
    past: Vec<f32>,
}

impl Search {
    fn new(start: i64, eos: i64) -> Self {
        Self {
            start,
            eos,
            beams: vec![Beam {
                tokens: vec![start],
                score: 0.,
            }],
            next: Vec::with_capacity(2),
            pool: Vec::with_capacity(4),
            past: Vec::new(),
        }
    }

    fn input_ids(&self, ids: &mut [i64; 2]) -> usize {
        let mut count = 0;
        for beam in &self.beams {
            let id = *beam.tokens.last().unwrap();
            if id != self.eos {
                ids[count] = id;
                count += 1;
            }
        }
        count
    }

    fn advance(&mut self, logits: &[f32], current: &[f32], width: usize) -> bool {
        // Preserve the old stable tie order: completed beams precede extensions.
        self.pool.clear();
        for (parent, beam) in self.beams.iter().enumerate() {
            if beam.tokens.last() == Some(&self.eos) {
                self.pool.push(Candidate {
                    parent,
                    score: beam.score,
                    extension: None,
                });
            }
        }
        let vocab = logits.len() / (self.beams.len() - self.pool.len());
        let mut rows = logits.chunks_exact(vocab).enumerate();
        for (parent, beam) in self.beams.iter().enumerate() {
            if beam.tokens.last() == Some(&self.eos) {
                continue;
            }
            let (row, logits) = rows.next().unwrap();
            let output = &beam.tokens;
            let n = output.len();
            let mut top = [(0, f32::NEG_INFINITY); 2];
            for (i, &v) in logits.iter().enumerate() {
                if v <= top[1].1 || i as i64 == self.start {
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
                self.pool.push(Candidate {
                    parent,
                    score: beam.score + (v - max) - z,
                    extension: Some((row, id as i64)),
                });
            }
        }
        let rank = |c: &Candidate| {
            let len = self.beams[c.parent].tokens.len() + usize::from(c.extension.is_some());
            c.score / len as f32
        };
        self.pool.sort_by(|a, b| rank(b).total_cmp(&rank(a)));

        // Fill only the two winning sequences, reusing their token storage.
        self.next.resize_with(2, Beam::default);
        let mut parents = [0; 2];
        let mut live = 0;
        for (beam, choice) in self.next.iter_mut().zip(&self.pool) {
            beam.tokens.clone_from(&self.beams[choice.parent].tokens);
            beam.score = choice.score;
            if let Some((row, id)) = choice.extension {
                beam.tokens.push(id);
                if id != self.eos {
                    parents[live] = row;
                    live += 1;
                }
            }
        }
        std::mem::swap(&mut self.beams, &mut self.next);
        update_history(&mut self.past, current, width, &parents[..live]);
        live == 0
    }
}

// The decoder returns one KV block per input row. Retain the stacked history
// between calls instead of splitting every beam and packing it again next step.
fn update_history(past: &mut Vec<f32>, current: &[f32], width: usize, parents: &[usize]) {
    let prefix = past.len() / (current.len() / width);
    past.reserve((parents.len() * (prefix + width)).saturating_sub(past.len()));
    match parents {
        [] => past.clear(),
        [0, 1] => {
            // [A B] -> [A a B b], moving only B.
            past.resize(2 * prefix + width, 0.);
            past.copy_within(prefix..2 * prefix, prefix + width);
            past[prefix..prefix + width].copy_from_slice(&current[..width]);
            past.extend_from_slice(&current[width..]);
        }
        [1, 0] => {
            // [A B] -> [A B b] -> [B b A a].
            past.extend_from_slice(&current[width..]);
            past.rotate_left(prefix);
            past.extend_from_slice(&current[..width]);
        }
        [row] | [row, _] => {
            // A single live beam or two children of the same parent.
            if *row == 1 {
                past.copy_within(prefix.., 0);
            }
            past.truncate(prefix);
            past.extend_from_slice(&current[row * width..(row + 1) * width]);
            if parents.len() == 2 {
                past.extend_from_within(..);
            }
        }
        _ => unreachable!("beam width is two"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_history_matches_individual_beam_copies() {
        let width = 3;
        for batch in [1, 2] {
            for step in [0, 1, 2, 7, 31] {
                let prefix = step * width;
                let old: Vec<_> = (0..batch * prefix).map(|i| i as f32).collect();
                let current: Vec<_> = (0..batch * width).map(|i| -1. - i as f32).collect();
                for parents in [&[][..], &[0], &[1], &[0, 0], &[1, 1], &[0, 1], &[1, 0]] {
                    if parents.iter().any(|&row| row >= batch) {
                        continue;
                    }
                    let mut expected = Vec::new();
                    for &row in parents {
                        expected.extend_from_slice(&old[row * prefix..(row + 1) * prefix]);
                        expected.extend_from_slice(&current[row * width..(row + 1) * width]);
                    }
                    let mut actual = old.clone();
                    update_history(&mut actual, &current, width, parents);
                    assert_eq!(
                        actual, expected,
                        "batch={batch} step={step} parents={parents:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn retained_search_matches_full_candidate_expansion() {
        // Six tokens: EOS 0, start 5. Small integer logits exercise stable ties.
        let mut seed = 13u32;
        for _ in 0..32 {
            let mut search = Search::new(5, 0);
            let mut reference = vec![(vec![5i64], 0f32, Vec::<f32>::new())];
            for step in 0..24 {
                let mut ids = [0; 2];
                let batch = search.input_ids(&mut ids);
                let mut pool = Vec::new();
                let mut active = Vec::new();
                for beam in reference {
                    if beam.0.last() == Some(&0) {
                        pool.push(beam);
                    } else {
                        active.push(beam);
                    }
                }
                assert_eq!(batch, active.len());
                let logits: Vec<_> = (0..6 * batch)
                    .map(|_| {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        (seed >> 29) as f32
                    })
                    .collect();
                let current: Vec<_> = (0..batch).map(|i| (2 * step + i) as f32).collect();
                for (row, (tokens, score, history)) in active.into_iter().enumerate() {
                    assert_eq!(ids[row], tokens[step]);
                    let values = &logits[6 * row..6 * (row + 1)];
                    let mut allowed: Vec<_> = (0..5)
                        .filter(|&id| {
                            !tokens
                                .windows(3)
                                .any(|w| tokens.ends_with(&w[..2]) && w[2] == id as i64)
                        })
                        .collect();
                    allowed.sort_by(|&a, &b| values[b].total_cmp(&values[a]));
                    let max = values[allowed[0]];
                    let z = values.iter().map(|x| (x - max).exp()).sum::<f32>().ln();
                    for &id in &allowed[..2] {
                        let mut seq = tokens.clone();
                        seq.push(id as i64);
                        let mut cache = Vec::new();
                        if id != 0 {
                            cache.extend_from_slice(&history);
                            cache.push(current[row]);
                        }
                        pool.push((seq, score + (values[id] - max) - z, cache));
                    }
                }
                pool.sort_by(|a, b| (b.1 / b.0.len() as f32).total_cmp(&(a.1 / a.0.len() as f32)));
                pool.truncate(2);
                let done = search.advance(&logits, &current, 1);
                assert_eq!(done, pool.iter().all(|b| b.0.last() == Some(&0)));
                assert_eq!(
                    search.past,
                    pool.iter()
                        .flat_map(|b| b.2.iter().copied())
                        .collect::<Vec<_>>()
                );
                for (beam, (seq, score, _)) in search.beams.iter().zip(&pool) {
                    assert_eq!(beam.tokens, *seq);
                    assert_eq!(beam.score.to_bits(), score.to_bits());
                }
                if done {
                    break;
                }
                reference = pool;
            }
        }
    }
}
