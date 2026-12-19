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
    let mut fluid = crate::speech::load(&cfg, &env)?;
    measure("fluid", || {
        Ok(fluid.transcribe_samples(pcm.clone(), 16000, 1, None)?.text)
    })?;
    drop(fluid);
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
