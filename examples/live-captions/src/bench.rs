//! Opt-in local benchmark. Time warm models separately and discard their text.
use crate::{
    config::Config,
    translate::{runtime, Translator},
};
use anyhow::{ensure, Result};
use parakeet_rs::Transcriber;
use std::time::Instant;

fn measure(label: &str, mut run: impl FnMut() -> Result<String>) -> Result<()> {
    let warmup = run()?;
    ensure!(!warmup.trim().is_empty(), "empty output for {label}");
    let mut times = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        let result = run()?;
        times.push(start.elapsed().as_millis());
        ensure!(result == warmup, "unstable output for {label}");
    }
    times.sort_unstable();
    println!("{label} median_ms={} samples_ms={times:?}", times[2]);
    Ok(())
}

#[test]
#[ignore = "requires prepared local models, ORT and CAPTIONS_WAV"]
fn benchmark() -> Result<()> {
    let cfg = Config::default();
    let env = runtime()?;
    let wav = std::env::var("CAPTIONS_WAV")?;
    let mut reader = hound::WavReader::open(wav)?;
    ensure!(
        reader.spec().channels == 1 && reader.spec().sample_rate == 16000,
        "use mono 16 kHz audio"
    );
    let pcm = reader
        .samples::<i16>()
        .map(|s| s.map(|v| v as f32 / 32768.))
        .collect::<Result<Vec<_>, _>>()?;
    if cfg.models.join(crate::speaker::MODEL).exists() {
        let mut extractor = crate::speaker::Extractor::open(&cfg, &env)?;
        let reference = extractor.segment(&pcm)?;
        let mut times = [0.; 5];
        for time in &mut times {
            let start = Instant::now();
            let vector = extractor.segment(&pcm)?;
            *time = start.elapsed().as_secs_f64() * 1000.;
            ensure!(vector == reference, "unstable embedding");
        }
        times.sort_by(f64::total_cmp);
        println!(
            "eres2net median_ms={:.2} rtf={:.4} samples_ms={times:.2?}",
            times[2],
            times[2] * 16. / pcm.len() as f64
        );
    }
    let mut fluid = crate::speech::load(&cfg, &env)?;
    measure("fluid", || {
        Ok(fluid.transcribe_samples(pcm.clone(), 16000, 1, None)?.text)
    })?;
    drop(fluid);
    if std::env::var_os("CAPTIONS_SPEECH_ONLY").is_some() {
        return Ok(());
    }
    for (direction, line) in [
        ("es-en", "Buenos días a todos, hoy estamos hablando en español y queremos probar los subtítulos."),
        ("en-es", "Good morning everyone. Today we are speaking English and testing the subtitles."),
    ] {
        let mut model = Translator::open(&env, &cfg.models, &cfg.model, direction)?;
        measure(direction, || model.translate(line))?;
    }
    Ok(())
}

pub fn compare(
    label: &str,
    route: &str,
    mut translate: impl FnMut(&str) -> anyhow::Result<String>,
) -> anyhow::Result<()> {
    use std::time::Instant;
    let lines = if route == "es-en" {
        ["Buenos días a todos, hoy estamos hablando en español y queremos probar los subtítulos.",
        "Si se corta el audio, avísame por el chat.", "Hay un poco de retraso, ¿verdad?"]
    } else {
        [
            "Good morning everyone. Today we are speaking English and testing the subtitles.",
            "I didn't catch the last part. Could you repeat it?",
            "Oh, the delay is a little high, right?",
        ]
    };
    let mut times = vec![];
    let mut reference = vec![];
    for line in lines {
        let result = translate(line)?;
        println!("{label} {route} text={result}");
        reference.push(result);
    }
    for _ in 0..3 {
        for (i, line) in lines.iter().enumerate() {
            let start = Instant::now();
            let result = translate(line)?;
            times.push(start.elapsed().as_millis());
            anyhow::ensure!(result == reference[i], "changed output");
        }
    }
    let mut ordered = times.clone();
    ordered.sort_unstable();
    println!(
        "{label} {route} median_ms={} samples_ms={times:?}",
        ordered[4]
    );
    Ok(())
}

#[test]
#[ignore = "requires all six translation models and ORT"]
fn translation_matrix() -> Result<()> {
    let cfg = Config::default();
    let env = runtime()?;
    for name in ["tiny", "small", "base"] {
        for route in ["es-en", "en-es"] {
            let start = Instant::now();
            let mut translator = Translator::open(&env, &cfg.models, name, route)?;
            println!("{name} {route} load_ms={}", start.elapsed().as_millis());
            compare(name, route, |text| translator.translate(text))?;
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires prepared models and ONNX Runtime"]
fn tuning() -> Result<()> {
    use crate::translate::OrtOptions;
    let cfg = Config::default();
    let env = runtime()?;
    let name = std::env::var("CAPTIONS_PRESET").unwrap_or(cfg.model);
    let route = std::env::var("CAPTIONS_ROUTE").unwrap_or_else(|_| "es-en".into());
    ensure!(matches!(name.as_str(), "tiny" | "small" | "base"));
    ensure!(matches!(route.as_str(), "es-en" | "en-es"));
    let baseline = OrtOptions {
        threads: 2,
        prepack: true,
        spin: true,
        pattern: true,
    };
    for (label, opt) in [
        ("reference", baseline),
        (
            "1t",
            OrtOptions {
                threads: 1,
                ..baseline
            },
        ),
        (
            "3t",
            OrtOptions {
                threads: 3,
                ..baseline
            },
        ),
        (
            "4t",
            OrtOptions {
                threads: 4,
                ..baseline
            },
        ),
        (
            "6t",
            OrtOptions {
                threads: 6,
                ..baseline
            },
        ),
        (
            "no-spin",
            OrtOptions {
                spin: false,
                ..baseline
            },
        ),
        (
            "no-pattern",
            OrtOptions {
                pattern: false,
                ..baseline
            },
        ),
        (
            "no-prepack",
            OrtOptions {
                prepack: false,
                ..baseline
            },
        ),
        ("repeat", baseline),
    ] {
        let t = Instant::now();
        let mut model = Translator::open_with(&env, &cfg.models, &name, &route, opt)?;
        println!("{label} {name} {route} load_ms={}", t.elapsed().as_millis());
        compare(label, &route, |line| model.translate(line))?;
    }
    Ok(())
}
