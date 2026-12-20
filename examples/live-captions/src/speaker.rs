use crate::{
    config::{self, Config},
    models, translate,
};
use anyhow::{ensure, Result};
use ort::{environment::Environment, session::Session, value::Tensor};
use rustfft::{num_complex::Complex32, FftPlanner};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

pub const MODEL: &str = "onnx/speaker.onnx";
const BINS: usize = 80;

pub struct Extractor {
    session: Session,
    fft: std::sync::Arc<dyn rustfft::Fft<f32>>,
    window: [f32; 400],
    filters: Vec<Vec<(usize, f32)>>,
}
impl Extractor {
    pub fn open(cfg: &Config, env: &Environment) -> Result<Self> {
        models::check(&cfg.models, MODEL)?;
        let session = translate::OrtOptions {
            threads: 4,
            ..Default::default()
        }
        .session(env, &cfg.models.join(MODEL))?;
        let mel = |hz: f32| 1127. * (1. + hz / 700.).ln();
        let low = mel(20.);
        let step = (mel(8000.) - low) / (BINS + 1) as f32;
        let filters = (0..BINS)
            .map(|i| {
                (0..256)
                    .filter_map(|k| {
                        let pos = (mel(k as f32 * 16000. / 512.) - low) / step;
                        let weight = 1. - (pos - (i + 1) as f32).abs();
                        (weight > 0.).then_some((k, weight))
                    })
                    .collect()
            })
            .collect();
        let window = std::array::from_fn(|i| {
            (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / 399.).cos()).powf(0.85)
        });
        Ok(Self {
            session,
            fft: FftPlanner::new().plan_fft_forward(512),
            window,
            filters,
        })
    }
    // One centered excerpt avoids most endpoint padding and bounds CPU time
    // even when continuous speech reaches the 15-second VAD limit.
    pub fn segment(&mut self, pcm: &[f32]) -> Result<Vec<f32>> {
        let length = pcm.len().min(32000);
        let start = (pcm.len() - length) / 2;
        self.extract(&pcm[start..start + length])
    }

    // Kaldi log filterbanks, 25 ms Povey window, 10 ms stride, utterance CMN.
    fn extract(&mut self, pcm: &[f32]) -> Result<Vec<f32>> {
        ensure!(pcm.len() >= 1600, "Speaker sample too short");
        let mut features = Vec::new();
        let mut sums = [0.; BINS];
        let mut scratch = vec![Complex32::default(); self.fft.get_inplace_scratch_len()];
        for frame in pcm.windows(400).step_by(160) {
            let mut spectrum = [Complex32::default(); 512];
            let mean = frame.iter().sum::<f32>() / 400.;
            let mut previous = frame[0] - mean;
            for (i, &sample) in frame.iter().enumerate() {
                let centered = sample - mean;
                spectrum[i].re = (centered - 0.97 * previous) * self.window[i];
                previous = centered;
            }
            self.fft.process_with_scratch(&mut spectrum, &mut scratch);
            for (sum, filter) in sums.iter_mut().zip(&self.filters) {
                let energy = filter
                    .iter()
                    .map(|&(k, w)| spectrum[k].norm_sqr() * w)
                    .sum::<f32>()
                    .max(f32::EPSILON)
                    .ln();
                *sum += energy;
                features.push(energy);
            }
        }
        let frames = features.len() / BINS;
        for (v, sum) in features.iter_mut().zip(sums.iter().cycle()) {
            *v -= sum / frames as f32;
        }
        let input = Tensor::from_array(([1, frames, BINS], features))?;
        let out = self.session.run(ort::inputs![input])?;
        normalize(out[0].try_extract_tensor::<f32>()?.1.to_vec())
    }
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn normalize(mut vector: Vec<f32>) -> Result<Vec<f32>> {
    let norm = cosine(&vector, &vector).sqrt();
    ensure!(
        vector.len() == 192 && norm.is_finite() && norm > 0.,
        "Invalid speaker vector"
    );
    for x in &mut vector {
        *x /= norm;
    }
    Ok(vector)
}

struct Speaker {
    id: usize,
    center: Vec<f32>,
    sum: Vec<f32>,
    last: Instant,
}
#[derive(Default)]
pub struct Cluster {
    active: Vec<Speaker>,
    next: usize,
    references: Vec<(String, Vec<f32>)>,
}
impl Cluster {
    pub fn load(cfg: &Config) -> Result<Self> {
        let mut cluster = Self::default();
        for (name, path) in &cfg.speakers.enrolled {
            cluster.references.push((
                name.clone(),
                normalize(serde_json::from_slice(&fs::read(path)?)?)?,
            ));
        }
        Ok(cluster)
    }
    pub fn assign(&mut self, cfg: &Config, embedding: Vec<f32>) -> Result<String> {
        let threshold = cfg.diarization.similarity_threshold;
        self.active
            .retain(|s| s.last.elapsed() < Duration::from_secs(1800));
        let nearest = self
            .active
            .iter_mut()
            .map(|s| {
                let score = cosine(&s.center, &embedding);
                (s, score)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let speaker = if let Some((speaker, _)) = nearest.filter(|(_, score)| *score >= threshold) {
            for (total, value) in speaker.sum.iter_mut().zip(embedding) {
                *total += value;
            }
            speaker.center = normalize(speaker.sum.clone())?;
            speaker.last = Instant::now();
            speaker
        } else {
            if self.active.len() >= cfg.diarization.max_speakers {
                let oldest = self
                    .active
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, s)| s.last)
                    .unwrap()
                    .0;
                self.active.swap_remove(oldest);
            }
            self.next += 1;
            self.active.push(Speaker {
                id: self.next,
                sum: embedding.clone(),
                center: embedding,
                last: Instant::now(),
            });
            self.active.last_mut().unwrap()
        };
        let known = self
            .references
            .iter()
            .map(|(name, v)| (name, cosine(v, &speaker.center)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        Ok(known
            .filter(|(_, score)| *score >= threshold)
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| format!("Speaker {}", speaker.id)))
    }
}

pub fn enroll(
    cfg: &Config,
    saved: &mut Config,
    profile: &Path,
    name: String,
    file: Option<&Path>,
) -> Result<()> {
    let mut extractor = Extractor::open(cfg, &translate::runtime()?)?;
    let pcm = crate::audio::reference(cfg, file)?;
    ensure!(
        pcm.len() >= 32000 && pcm.iter().any(|x| x.abs() > 0.005),
        "Provide at least two seconds of audible speech"
    );
    let vector = extractor.extract(&pcm)?;
    let dir = config::data().join("speakers");
    fs::create_dir_all(&dir)?;
    let mut tmp = tempfile::Builder::new()
        .prefix("voice-")
        .suffix(".json")
        .tempfile_in(dir)?;
    serde_json::to_writer(&mut tmp, &vector)?;
    let (_, path) = tmp.keep()?;
    saved.speakers.enrolled.insert(name, path.clone());
    if let Err(error) = saved.save(profile) {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

#[test]
fn stable_clusters_and_eviction() -> Result<()> {
    let mut cfg = Config::default();
    cfg.diarization.max_speakers = 2;
    let vector = |index: usize| {
        let mut v = vec![0.; 192];
        v[index] = 1.;
        v
    };
    let mut cluster = Cluster::default();
    assert_eq!(cluster.assign(&cfg, vector(0))?, "Speaker 1");
    assert_eq!(cluster.assign(&cfg, vector(1))?, "Speaker 2");
    assert_eq!(cluster.assign(&cfg, vector(0))?, "Speaker 1");
    cluster.references.push(("Ana".into(), vector(2)));
    assert_eq!(cluster.assign(&cfg, vector(2))?, "Ana");
    assert_eq!(cluster.active.len(), 2);
    assert_eq!(cluster.assign(&cfg, vector(1))?, "Speaker 4");
    assert!(normalize(vec![0.; 192]).is_err());
    Ok(())
}
