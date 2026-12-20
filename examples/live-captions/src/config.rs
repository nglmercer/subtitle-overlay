use crate::i18n::{tr, Language};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use subtitle_overlay::{
    BackendPreference, Caption, CaptionStyle, OutputTarget, Overflow, Overlay, Placement, Span,
};

pub fn data() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/share")
        })
        .join("subtitle-overlay")
}
pub fn path() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("subtitle-overlay/config.toml")
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Input {
    pub source: String,
    pub system: String,
    pub mic_label: String,
    pub system_label: String,
}
impl Default for Input {
    fn default() -> Self {
        Self {
            source: "mic".into(),
            system: "default".into(),
            mic_label: "You".into(),
            system_label: "Remote".into(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Diarization {
    pub enabled: bool,
    pub similarity_threshold: f32,
    pub max_speakers: usize,
}
impl Default for Diarization {
    fn default() -> Self {
        Self {
            enabled: false,
            similarity_threshold: 0.6,
            max_speakers: 8,
        }
    }
}
#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Speakers {
    pub enrolled: std::collections::BTreeMap<String, PathBuf>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub input: Input,
    pub diarization: Diarization,
    pub speakers: Speakers,
    pub language: Language,
    pub mic: String,
    pub noise_reduction: String,
    // Runtime override for CLI diagnostics only. The desktop always probes Vulkan.
    #[serde(skip)]
    pub speech_device: String,
    pub mode: String,
    pub model: String,
    pub models: PathBuf,
    pub partials: bool,
    pub partial_ms: u64,
    pub backend: String,
    pub monitor: String,
    pub placement: Placement,
    pub ttl_ms: u64,
    pub dynamic_duration: bool,
    pub min_duration_ms: u64,
    pub max_duration_ms: u64,
    pub margin: u32,
    pub max_width: u32,
    pub max_lines: u32,
    pub family: String,
    pub font_size: f32,
    pub outline_width: u32,
    pub foreground: String,
    pub translation_color: String,
}
impl Default for Config {
    fn default() -> Self {
        let models = env::var_os("SUBTITLE_MODELS")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let installed = data().join("models");
                if installed.is_dir() {
                    return installed;
                }
                if let Ok(exe) = std::env::current_exe() {
                    if let Some(repo) = exe
                        .ancestors()
                        .find(|p| p.ends_with("target"))
                        .and_then(Path::parent)
                    {
                        let local = repo.join("models");
                        if local.is_dir()
                            && repo.join("examples/live-captions/Cargo.toml").is_file()
                        {
                            return local;
                        }
                    }
                }
                installed
            });
        Self {
            language: Language::System,
            input: Input::default(),
            diarization: Diarization::default(),
            speakers: Speakers::default(),
            mic: "default".into(),
            noise_reduction: "rnnoise".into(),
            speech_device: "vulkan".into(),
            mode: "bilingual".into(),
            model: "tiny".into(),
            models,
            partials: true,
            partial_ms: 1800,
            backend: "auto".into(),
            monitor: "all".into(),
            placement: Placement::BottomCenter,
            ttl_ms: 5000,
            dynamic_duration: false,
            min_duration_ms: 2000,
            max_duration_ms: 8000,
            margin: 48,
            max_width: 1200,
            max_lines: 4,
            family: String::new(),
            font_size: 32.,
            outline_width: 2,
            foreground: "#ffffff".into(),
            translation_color: "#91e7ff".into(),
        }
    }
}
fn color(s: &str) -> Result<u32> {
    ensure!(
        s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()),
        tr("Enter a color in #RRGGBB format", "Color esperado #RRGGBB")
    );
    Ok(0xff000000 | u32::from_str_radix(&s[1..], 16)?)
}
impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        Self::parse(&bytes)
    }
    pub fn parse(bytes: &str) -> Result<Self> {
        let mut table: toml::Table = toml::from_str(bytes)
            .context(tr("Check the TOML syntax", "Revisa la sintaxis TOML"))?;
        // Obsolete service and provisional prefix controls from the first desktop client.
        for field in ["fluid_dir", "translate_stable_prefix", "speech_device"] {
            table.remove(field);
        }
        let mut c: Self = table.try_into().context(tr(
            "Invalid profile settings",
            "Ajustes del perfil no válidos",
        ))?;
        if let Ok(rest) = c.models.strip_prefix("~") {
            c.models = PathBuf::from(env::var_os("HOME").context("HOME")?).join(rest);
        }
        c.validate()?;
        Ok(c)
    }
    pub fn partial_interval(&self) -> u64 {
        if self.partials && self.mode != "translation" {
            self.partial_ms
        } else {
            0
        }
    }
    pub fn origin(&self, id: u64) -> &'static str {
        match self.input.source.as_str() {
            "both" if id % 2 == 1 => "mic",
            "mic" => "mic",
            _ => "system",
        }
    }
    pub fn diarize(&self) -> bool {
        self.input.source != "mic" && self.diarization.enabled
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.input.source.as_str(), "mic" | "system" | "both")
                && !self.input.system.trim().is_empty()
                && !self.input.system.contains('\0'),
            "Invalid audio source"
        );
        ensure!(
            [&self.input.mic_label, &self.input.system_label]
                .into_iter()
                .chain(self.speakers.enrolled.keys())
                .all(|s| !s.trim().is_empty() && !s.chars().any(char::is_control)),
            "Invalid speaker label"
        );
        ensure!(
            self.diarization.max_speakers > 0
                && (0.0..=1.0).contains(&self.diarization.similarity_threshold),
            "Invalid diarization settings"
        );
        ensure!(
            matches!(self.speech_device.as_str(), "vulkan" | "cpu"),
            tr("Invalid speech backend", "Aceleración de voz no válida")
        );
        ensure!(
            matches!(
                self.noise_reduction.as_str(),
                "off" | "rnnoise" | "nano" | "large"
            ),
            tr(
                "Invalid noise reduction mode",
                "Reducción de ruido no válida"
            )
        );
        ensure!(
            matches!(self.model.as_str(), "tiny" | "small" | "base"),
            tr("Invalid model", "Modelo no válido")
        );
        ensure!(
            matches!(self.mode.as_str(), "original" | "translation" | "bilingual"),
            tr("Invalid caption mode", "Modo no válido")
        );
        ensure!(
            matches!(self.backend.as_str(), "auto" | "x11" | "wayland" | "gnome"),
            tr("Invalid display backend", "Backend no válido")
        );
        ensure!(
            (200..=5000).contains(&self.partial_ms) && (300..=60000).contains(&self.ttl_ms),
            tr(
                "Check the update interval and caption duration",
                "Duración no válida"
            )
        );
        ensure!(
            !self.monitor.trim().is_empty()
                && !self.mic.trim().is_empty()
                && !self.mic.contains('\0')
                && self.models.is_absolute(),
            tr(
                "Check the monitor, microphone and absolute model path",
                "Revisa pantalla, micrófono y ruta absoluta de los modelos"
            )
        );
        ensure!(
            (300..=60000).contains(&self.min_duration_ms)
                && (self.min_duration_ms..=60000).contains(&self.max_duration_ms),
            tr(
                "Use 300–60000 ms and keep the minimum at or below the maximum.",
                "Usa entre 300 y 60000 ms. El mínimo no puede superar el máximo."
            )
        );
        color(&self.translation_color)?;
        self.style()?.validate().context(tr(
            "Check the text size, margins and line limits",
            "Revisa el tamaño del texto, los márgenes y las líneas",
        ))?;
        Ok(())
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        use std::io::Write;
        self.validate()?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(toml::to_string_pretty(self)?.as_bytes())?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
    pub fn style(&self) -> Result<CaptionStyle> {
        Ok(CaptionStyle {
            font_size: self.font_size,
            min_font_size: self.font_size.min(14.),
            family: self.family.clone(),
            margin: self.margin,
            foreground: color(&self.foreground)?,
            outline_width: self.outline_width,
            max_width: self.max_width,
            max_lines: self.max_lines,
            overflow: Overflow::Shrink,
            ..Default::default()
        })
    }
    pub fn overlay(&self) -> Result<Overlay> {
        let backend = match self.backend.as_str() {
            "x11" => BackendPreference::X11,
            "wayland" => BackendPreference::Wayland,
            "gnome" => BackendPreference::Gnome,
            _ => BackendPreference::Auto,
        };
        let target = if self.monitor == "all" {
            OutputTarget::All
        } else {
            OutputTarget::Name(self.monitor.clone())
        };
        Ok(Overlay::builder()
            .backend(backend)
            .target(target)
            .style(self.style()?)
            .build()?)
    }
    pub fn translation_budget_ms(&self) -> u64 {
        if self.dynamic_duration {
            self.max_duration_ms
        } else {
            self.ttl_ms
        }
    }
    pub fn reading_time(&self, original: &str, translation: Option<&str>) -> Duration {
        if !self.dynamic_duration {
            return Duration::from_millis(self.ttl_ms);
        }
        let count = |text: &str| text.trim().chars().count() as u64;
        let source = count(original);
        let length = match translation.filter(|t| !t.trim().is_empty()) {
            Some(t) if self.mode == "translation" => count(t),
            Some(t) if self.mode == "bilingual" => source.max(count(t)),
            _ => source,
        };
        let ms = (length * 1000).div_ceil(15);
        Duration::from_millis(ms.clamp(self.min_duration_ms, self.max_duration_ms))
    }
    pub fn caption(
        &self,
        id: &str,
        original: &str,
        translated: Option<&str>,
        ttl: Duration,
    ) -> Result<Caption> {
        let mut caption = Caption::new(id, original).ttl(ttl);
        caption.placement = self.placement;
        if let Some(t) = translated.filter(|v| !v.trim().is_empty() && self.mode != "original") {
            if self.mode == "translation" {
                caption.text.clear()
            } else {
                caption.text.push('\n')
            }
            let start = caption.text.len();
            caption.text.push_str(t);
            caption.spans.push(Span {
                start,
                end: caption.text.len(),
                color: color(&self.translation_color)?,
            });
        }
        Ok(caption)
    }
    #[cfg(feature = "desktop")]
    pub fn needs_restart(&self, other: &Self) -> bool {
        self.input != other.input
            || self.diarization != other.diarization
            || self.speakers != other.speakers
            || self.mic != other.mic
            || self.noise_reduction != other.noise_reduction
            || self.models != other.models
            || self.speech_device != other.speech_device
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_and_dynamic_reading_time() -> Result<()> {
        let mut cfg = Config::parse("ttl_ms = 4800")?;
        let medium = "á".repeat(60);
        let long = "x".repeat(180);
        assert_eq!(cfg.reading_time("sí", Some(&long)).as_millis(), 4800);
        cfg.dynamic_duration = true;
        assert_eq!(cfg.reading_time("sí", None).as_secs(), 2);
        assert_eq!(
            cfg.reading_time("sí", Some(&medium)),
            Duration::from_secs(4)
        );
        assert_eq!(
            cfg.reading_time(&medium, Some("ok")),
            Duration::from_secs(4)
        );
        assert_eq!(cfg.reading_time("sí", Some(&long)).as_secs(), 8);
        cfg.mode = "original".into();
        assert_eq!(cfg.reading_time("sí", Some(&long)).as_secs(), 2);
        cfg.mode = "translation".into();
        assert_eq!(cfg.reading_time(&long, Some(&medium)).as_secs(), 4);
        assert_eq!(cfg.reading_time(&medium, Some(" ")).as_secs(), 4);
        cfg.min_duration_ms = 4200;
        cfg.max_duration_ms = 6200;
        assert_eq!(cfg.reading_time(&medium, None).as_millis(), 4200);
        assert_eq!(cfg.reading_time(&long, None).as_millis(), 6200);
        assert_eq!(Config::parse(&toml::to_string(&cfg)?)?, cfg);
        cfg.min_duration_ms = 6300;
        assert!(cfg.validate().is_err());
        Ok(())
    }
    #[test]
    fn language_roundtrip() -> Result<()> {
        assert_eq!(Config::parse("")?.language, Language::System);
        for (code, language) in [
            ("es", Language::Spanish),
            ("en", Language::English),
            ("system", Language::System),
        ] {
            let cfg = Config::parse(&format!("language='{code}'"))?;
            assert_eq!(cfg.language, language);
            assert_eq!(Config::parse(&toml::to_string(&cfg)?)?, cfg);
            #[cfg(feature = "desktop")]
            assert!(!cfg.needs_restart(&Config::default()));
        }
        assert!(Config::parse("language='unsupported'").is_err());
        Ok(())
    }

    #[test]
    fn config_roundtrip() -> Result<()> {
        let d = tempfile::tempdir()?;
        let p = d.path().join("cfg.toml");
        let mut c = Config::default();
        c.save(&p)?;
        assert_eq!(Config::load(&p)?, c);
        c.foreground = "bad".into();
        assert!(c.save(&p).is_err());
        assert_eq!(Config::load(&p)?, Config::default());
        assert_eq!(
            Config::parse("speech_device='cpu'")?.speech_device,
            "vulkan"
        );
        assert!(!fs::read_to_string(&p)?.contains("speech_device"));
        assert!(Config::parse("model='../../foo'").is_err());
        Ok(())
    }
    #[cfg(feature = "desktop")]
    #[test]
    fn live_changes_preserve_capture() {
        let original = Config::default();
        let mut new = Config {
            mode: "translation".into(),
            model: "small".into(),
            partial_ms: 640,
            ttl_ms: 1000,
            ..original.clone()
        };
        assert!(!original.needs_restart(&new));
        assert_eq!(new.partial_interval(), 0);
        new.mode = "bilingual".into();
        assert_eq!(new.partial_interval(), 640);
        new.mic = "other".into();
        assert!(original.needs_restart(&new));
    }

    #[test]
    fn unicode() -> Result<()> {
        let c = Config::default().caption("1", "¡Hola!", Some("Hello"), Duration::from_secs(1))?;
        assert_eq!(&c.text[c.spans[0].start..], "Hello");
        Ok(())
    }
}
