use crate::{config::Config, engine::SpeechStatus, i18n::tr, translate};
use anyhow::{ensure, Result};
use libpulse_binding::{
    sample::{Format, Spec},
    stream::Direction,
};
use libpulse_simple_binding::Simple;
use ort::{
    environment::Environment,
    session::Session,
    value::{Tensor, TensorRef},
};
use std::{path::Path, thread, time::Duration};

#[cfg(feature = "desktop")]
pub mod apps;
mod input;
mod noise;

const FRAME: usize = 512;
pub struct Segment {
    pub pcm: Vec<f32>,
    pub complete: bool,
}

struct Vad {
    session: Session,
    state: [f32; 256],
    window: [f32; 576],
    sample_rate: Tensor<i64>,
}
impl Vad {
    fn probability(&mut self, samples: &[f32]) -> Result<f32> {
        self.window.copy_within(512.., 0);
        self.window[64..].copy_from_slice(samples);
        let out = self.session.run(ort::inputs![
          "input"=>TensorRef::from_array_view(([1,576],&self.window[..]))?,
          "state"=>TensorRef::from_array_view(([2,1,128],&self.state[..]))?,
          "sr"=>&self.sample_rate
        ])?;
        let (_, next) = out["stateN"].try_extract_tensor::<f32>()?;
        self.state.copy_from_slice(next);
        Ok(out["output"].try_extract_tensor::<f32>()?.1[0])
    }
}

/// 32 ms blocks. Include a short pre-roll and split long utterances before
/// they exceed Fluid's intended context window.
#[derive(Default)]
struct Endpoint {
    live: bool,
    candidate: bool,
    quiet: usize,
    pcm: Vec<f32>,
    last_partial: usize,
}
impl Endpoint {
    fn push(&mut self, block: &[f32], prob: f32, partial_ms: Option<u64>) -> Option<Segment> {
        self.pcm.extend_from_slice(block);
        // Reject isolated spikes. Pre-roll retains the first speech block.
        if !self.live {
            self.live = self.candidate && prob >= 0.5;
            self.candidate = prob >= 0.5;
        }
        if !self.live {
            if self.pcm.len() > FRAME * 6 {
                self.pcm.drain(..FRAME);
            }
            return None;
        }
        if prob < 0.35 {
            self.quiet += 1
        } else {
            self.quiet = 0
        }
        if self.quiet >= 10 || self.pcm.len() >= 16000 * 15 {
            let segment = Segment {
                pcm: std::mem::take(&mut self.pcm),
                complete: true,
            };
            *self = Self::default();
            return Some(segment);
        }
        if partial_ms.is_some_and(|ms| self.pcm.len() - self.last_partial >= ms as usize * 16)
            && self.quiet == 0
        {
            self.last_partial = self.pcm.len();
            return Some(Segment {
                pcm: self.pcm.clone(),
                complete: false,
            });
        }
        None
    }
}
fn pulse(device: &str) -> Result<Simple> {
    let spec = Spec {
        format: Format::S16NE,
        channels: 1,
        rate: 16000,
    };
    Simple::new(
        None,
        tr("Live Captions", "Subtítulos en vivo"),
        Direction::Record,
        (device != "default").then_some(device),
        tr("Speech", "Voz"),
        &spec,
        None,
        Some(&libpulse_binding::def::BufferAttr {
            fragsize: (FRAME * 2) as u32,
            maxlength: u32::MAX,
            tlength: u32::MAX,
            prebuf: u32::MAX,
            minreq: u32::MAX,
        }),
    )
    .map_err(|e| anyhow::anyhow!("{} · {e}", tr("Input unavailable", "Entrada no disponible")))
}
pub fn capture(
    env: &Environment,
    cfg: &Config,
    file: Option<&Path>,
    interval: &std::sync::atomic::AtomicU64,
    running: impl Fn() -> bool,
    mut emit: impl FnMut(Segment) -> bool,
    mut state: impl FnMut(SpeechStatus),
) -> Result<()> {
    crate::models::check(&cfg.models, "onnx/fluid/silero_vad.onnx")?;
    let mut vad = Vad {
        session: translate::OrtOptions {
            threads: 1,
            ..Default::default()
        }
        .session(env, &cfg.models.join("onnx/fluid/silero_vad.onnx"))?,
        state: [0.; 256],
        sample_rate: Tensor::from_array((Vec::<usize>::new(), vec![16000i64]))?,
        window: [0.; 576],
    };
    let mut endpoint = Endpoint::default();
    let mut noise = noise::Filter::new(cfg)?;
    let delayed = noise.is_some();
    let mut process = |samples: &[f32; FRAME]| -> Result<bool> {
        let (samples, detection) = match &mut noise {
            Some(filter) => {
                let Some(pair) = filter.push(samples)? else {
                    return Ok(true);
                };
                pair
            }
            None => (&samples[..], &samples[..]),
        };
        let probability = vad.probability(detection)?;
        let ms = interval.load(std::sync::atomic::Ordering::Acquire);
        Ok(endpoint
            .push(samples, probability, (ms > 0).then_some(ms))
            .is_none_or(&mut emit))
    };
    let mut samples = [0.; FRAME];
    if let Some(path) = file {
        let mut reader = wav(path)?;
        let mut stream = reader.samples::<i16>();
        while running() {
            let mut read = 0;
            samples.fill(0.);
            for (s, raw) in samples.iter_mut().zip(stream.by_ref()) {
                *s = raw? as f32 / 32768.;
                read += 1;
            }
            if read == 0 {
                break;
            }
            if !process(&samples)? {
                return Ok(());
            }
        }
        // Deliver the final original frame after the denoiser's one-block delay.
        if running() && delayed && !process(&[0.; FRAME])? {
            return Ok(());
        }
        if running() && endpoint.live {
            emit(Segment {
                pcm: endpoint.pcm,
                complete: true,
            });
        }
    } else {
        let mut failures = 0;
        while running() {
            let result = (|| -> Result<()> {
                let input = input::Input::open(cfg, cfg.input.source == "system")?;
                state(SpeechStatus::Listening);
                while let Some(raw) = input.read(&running)? {
                    if !running() {
                        return Ok(());
                    }
                    failures = 0;
                    for (s, b) in samples.iter_mut().zip(raw.as_chunks::<2>().0) {
                        *s = i16::from_ne_bytes([b[0], b[1]]) as f32 / 32768.;
                    }
                    if !process(&samples)? {
                        return Ok(());
                    }
                }
                Ok(())
            })();
            if result.is_ok() {
                return result;
            }
            failures += 1;
            if failures >= 3 {
                return result;
            }
            state(SpeechStatus::Reconnecting);
            for _ in 0..10 {
                if !running() {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(75));
            }
        }
    }
    Ok(())
}
#[cfg(feature = "desktop")]
#[derive(Default)]
pub struct Sources {
    pub devices: Vec<String>,
    pub applications: Vec<apps::Application>,
}
#[cfg(feature = "desktop")]
pub fn sources() -> Sources {
    Sources {
        devices: pulse_sources(),
        applications: apps::applications(),
    }
}
#[cfg(feature = "desktop")]
fn pulse_sources() -> Vec<String> {
    use libpulse_binding::{
        callbacks::ListResult,
        context::{Context, FlagSet, State},
        mainloop::standard::Mainloop,
    };
    use std::{cell::RefCell, rc::Rc, time::Instant};
    let defaults = vec!["default".to_string()];
    let Some(mut mainloop) = Mainloop::new() else {
        return defaults;
    };
    let Some(mut ctx) = Context::new(&mainloop, tr("Live Captions", "Subtítulos en vivo")) else {
        return defaults;
    };
    if ctx.connect(None, FlagSet::NOAUTOSPAWN, None).is_err() {
        return defaults;
    }
    let start = Instant::now();
    while !matches!(ctx.get_state(), State::Ready) {
        if matches!(ctx.get_state(), State::Failed | State::Terminated)
            || start.elapsed() > Duration::from_secs(2)
        {
            return defaults;
        }
        mainloop.iterate(false);
        thread::sleep(Duration::from_millis(10));
    }
    let devices = Rc::new(RefCell::new(defaults));
    let found = devices.clone();
    let op = ctx.introspect().get_source_info_list(move |item| {
        if let ListResult::Item(source) = item {
            if let Some(name) = &source.name {
                found.borrow_mut().push(name.to_string());
            }
        }
    });
    while op.get_state() == libpulse_binding::operation::State::Running
        && start.elapsed() < Duration::from_secs(3)
    {
        mainloop.iterate(false);
        thread::sleep(Duration::from_millis(10));
    }
    ctx.disconnect();
    let list = devices.borrow().clone();
    list
}

fn wav(path: &Path) -> Result<hound::WavReader<std::io::BufReader<std::fs::File>>> {
    let reader = hound::WavReader::open(path)?;
    let fmt = reader.spec();
    ensure!(
        fmt.channels == 1
            && fmt.sample_rate == 16000
            && fmt.bits_per_sample == 16
            && fmt.sample_format == hound::SampleFormat::Int,
        tr(
            "Use a mono 16 kHz, 16-bit PCM WAV file",
            "Se necesita WAV PCM mono de 16 kHz y 16 bits"
        )
    );

    Ok(reader)
}
pub fn reference(cfg: &Config, file: Option<&Path>) -> Result<Vec<f32>> {
    if let Some(path) = file {
        return Ok(wav(path)?
            .samples::<i16>()
            .take(80000)
            .map(|v| v.map(|x| x as f32 / 32768.))
            .collect::<Result<_, _>>()?);
    }
    let input = input::Input::open(cfg, cfg.input.source == "system")?;
    eprintln!("Recording five seconds for enrollment…");
    let mut pcm = Vec::new();
    let start = std::time::Instant::now();
    while pcm.len() < 80000 {
        let Some(raw) = input.read(&|| start.elapsed() < Duration::from_secs(10))? else {
            anyhow::bail!("No audio received")
        };
        pcm.extend(
            raw.as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_ne_bytes(*b) as f32 / 32768.),
        );
    }
    Ok(pcm)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires local Silero and ONNX Runtime"]
    fn vad_cadence() -> Result<()> {
        use std::time::Instant;
        let env = translate::runtime()?;
        let cfg = Config::default();
        crate::models::check(&cfg.models, "onnx/fluid/silero_vad.onnx")?;
        let model = cfg.models.join("onnx/fluid/silero_vad.onnx");
        let mut reference = None;
        for (threads, spin) in [(2, true), (1, true), (2, false), (1, false)] {
            let mut vad = Vad {
                session: translate::OrtOptions {
                    threads,
                    spin,
                    ..Default::default()
                }
                .session(&env, &model)?,
                state: [0.; 256],
                window: [0.; 576],
                sample_rate: Tensor::from_array((Vec::<usize>::new(), vec![16000i64]))?,
            };
            let ticks = || -> Result<u64> {
                let stat = std::fs::read_to_string("/proc/self/stat")?;
                let fields = stat
                    .rsplit_once(')')
                    .unwrap()
                    .1
                    .split_whitespace()
                    .collect::<Vec<_>>();
                Ok(fields[11].parse::<u64>()? + fields[12].parse::<u64>()?)
            };
            let before = ticks()?;
            let start = Instant::now();
            let mut times = vec![];
            let mut outputs = Vec::new();
            for frame in 0..64 {
                let t = Instant::now();
                let p = vad.probability(&[0.; FRAME])?;
                outputs.push(p >= 0.5);
                times.push(t.elapsed().as_micros());
                thread::sleep(
                    Duration::from_millis((frame + 1) * 32).saturating_sub(start.elapsed()),
                );
            }
            times.sort_unstable();
            println!(
                "vad threads={threads} spin={spin} median_us={} p95_us={} ticks={}",
                times[32],
                times[60],
                ticks()? - before
            );
            assert_eq!(&outputs, reference.get_or_insert_with(|| outputs.clone()));
        }
        Ok(())
    }
    #[test]
    fn no_silence_and_one_final() {
        let mut v = Endpoint::default();
        let frame = [0.; FRAME];
        for _ in 0..100 {
            assert!(v.push(&frame, 0., None).is_none());
        }
        assert!(v.pcm.len() <= 6 * FRAME);
        assert!(v.push(&frame, 0.8, Some(200)).is_none());
        for _ in 0..12 {
            assert!(v.push(&frame, 0., None).is_none());
        }
        assert!(v.push(&frame, 0.8, Some(200)).is_none());
        assert!(v.push(&frame, 0.8, Some(200)).is_some());
        for _ in 0..9 {
            assert!(v.push(&frame, 0., None).is_none());
        }
        assert!(v.push(&frame, 0., None).unwrap().complete);
        assert!(!v.live);
    }
}
