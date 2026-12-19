//! Align the filtered signal used by Silero with the original PCM used by ASR.
use super::{Config, FRAME};
use anyhow::{ensure, Result};
use nnnoiseless::{engine::Engine, DenoiseState, Resampler};

enum Backend {
    Rnnoise {
        state: Box<DenoiseState<'static>>,
        skip: usize,
    },
    Nano(Box<Nano>),
    Large(Box<Engine>),
}

// Nano uses 512-sample hops and four recurrent caches. Share the same
// ONNX Runtime environment as Silero and skip one initial hop of delay.
struct Nano {
    session: ort::session::Session,
    overlap: [[f32; 512]; 2],
    hidden: [[f32; 480]; 2],
    primed: bool,
}

impl Nano {
    fn open(path: &std::path::Path) -> Result<Self> {
        let session = crate::translate::OrtOptions {
            threads: 1,
            spin: false,
            ..Default::default()
        }
        .session(&crate::translate::runtime()?, path)?;
        Ok(Self {
            session,
            overlap: [[0.; 512]; 2],
            hidden: [[0.; 480]; 2],
            primed: false,
        })
    }

    fn process(&mut self, frame: &[f32; 512], clean: &mut Vec<f32>) -> Result<()> {
        use ort::value::TensorRef;
        let out = self.session.run(ort::inputs![
            "wav_in" => TensorRef::from_array_view(([1,512], &frame[..]))?,
            "cache_in_0" => TensorRef::from_array_view(([1,512], &self.overlap[0][..]))?,
            "cache_in_1" => TensorRef::from_array_view(([1,512], &self.overlap[1][..]))?,
            "cache_in_2" => TensorRef::from_array_view(([1,24,20], &self.hidden[0][..]))?,
            "cache_in_3" => TensorRef::from_array_view(([1,24,20], &self.hidden[1][..]))?,
        ])?;
        let audio = out["wav_out"].try_extract_tensor::<f32>()?.1;
        ensure!(audio.iter().all(|x| x.is_finite()), "Invalid Nano output");
        if self.primed {
            clean.extend_from_slice(audio);
        }
        self.primed = true;
        for (state, name) in self.overlap.iter_mut().zip(["cache_out_0", "cache_out_1"]) {
            state.copy_from_slice(out[name].try_extract_tensor::<f32>()?.1);
        }
        for (state, name) in self.hidden.iter_mut().zip(["cache_out_2", "cache_out_3"]) {
            state.copy_from_slice(out[name].try_extract_tensor::<f32>()?.1);
        }
        Ok(())
    }
}

pub(super) struct Filter {
    backend: Backend,
    up: Resampler,
    down: Resampler,
    input: Vec<f32>,
    clean: Vec<f32>,
    detection: Vec<f32>,
    previous: Option<[f32; FRAME]>,
    original: [f32; FRAME],
}

impl Filter {
    pub(super) fn new(cfg: &Config) -> Result<Option<Self>> {
        let backend = match cfg.noise_reduction.as_str() {
            "off" => return Ok(None),
            "nano" | "large" => {
                let path = crate::models::denoiser(cfg).unwrap();
                crate::models::check(&cfg.models, path)?;
                let path = cfg.models.join(path);
                if cfg.noise_reduction == "nano" {
                    Backend::Nano(Box::new(Nano::open(&path)?))
                } else {
                    Backend::Large(Box::new(Engine::from_path(path)?))
                }
            }
            "rnnoise" => {
                let state = DenoiseState::new();
                Backend::Rnnoise {
                    skip: state.latency_frames(),
                    state,
                }
            }
            _ => anyhow::bail!("Unknown noise reduction mode"),
        };
        Ok(Some(Self {
            backend,
            up: Resampler::new(16000., 48000., 1),
            down: Resampler::new(48000., 16000., 1),
            input: Vec::new(),
            clean: Vec::new(),
            detection: Vec::new(),
            previous: None,
            original: [0.; FRAME],
        }))
    }

    // All backends buffer less than 32 ms including resampling. Feed one
    // extra block of zeros at EOF to recover the final aligned frame.
    pub(super) fn push(&mut self, samples: &[f32; FRAME]) -> Result<Option<(&[f32], &[f32])>> {
        self.up.process(samples, &mut self.input);
        self.clean.clear();
        match &mut self.backend {
            Backend::Nano(model) => {
                let (frames, _) = self.input.as_chunks::<512>();
                let consumed = frames.len() * 512;
                for frame in frames {
                    model.process(frame, &mut self.clean)?;
                }
                self.input.drain(..consumed);
            }
            Backend::Large(model) => {
                model.process(&self.input, &mut self.clean)?;
                self.input.clear();
            }
            Backend::Rnnoise { state, skip } => {
                const HOP: usize = DenoiseState::FRAME_SIZE;
                let mut out = [0.; HOP];
                for frame in self.input.as_chunks_mut::<HOP>().0 {
                    for x in frame.iter_mut() {
                        *x *= 32768.;
                    }
                    state.process_frame(&mut out, frame);
                    if *skip > 0 {
                        *skip -= 1;
                    } else {
                        self.clean.extend(out.iter().map(|x| x / 32768.));
                    }
                }
                self.input.drain(..self.input.len() / HOP * HOP);
            }
        }
        if self.detection.len() >= FRAME {
            self.detection.drain(..FRAME);
        }
        self.down.process(&self.clean, &mut self.detection);
        let Some(previous) = self.previous.replace(*samples) else {
            return Ok(None);
        };
        ensure!(
            self.detection.len() >= FRAME,
            "Denoiser exceeded one block of latency"
        );
        self.original = previous;
        Ok(Some((&self.original, &self.detection[..FRAME])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alignment(mode: &str) -> Result<()> {
        let cfg = Config {
            noise_reduction: mode.into(),
            ..Config::default()
        };
        let mut filter = Filter::new(&cfg)?.unwrap();
        let mut prior = [0.; FRAME];
        assert!(filter.push(&prior)?.is_none());
        for i in 1..=20 {
            let next = [(i - 1) as f32 / 100.; FRAME];
            let (original, detection) = filter.push(&next)?.unwrap();
            assert_eq!(original, prior);
            assert_eq!(detection.len(), FRAME);
            assert!(detection.iter().all(|x| x.is_finite()));
            if i == 1 {
                assert!(detection.iter().all(|x| x.abs() < 0.001));
            }
            prior = next;
        }
        assert_eq!(filter.push(&[0.; FRAME])?.unwrap().0, prior);
        Ok(())
    }

    #[test]
    fn rnnoise_alignment() -> Result<()> {
        alignment("rnnoise")
    }

    #[test]
    #[ignore = "requires prepared FastEnhancer Nano and ONNX Runtime"]
    fn nano_alignment() -> Result<()> {
        alignment("nano")
    }

    #[test]
    #[ignore = "requires prepared FastEnhancer Large"]
    fn large_alignment() -> Result<()> {
        alignment("large")
    }
}
