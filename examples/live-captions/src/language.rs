use crate::i18n::tr;
use fasttext_pure_rs::FastText;
use std::path::Path;
use whatlang::Lang;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Spanish,
    English,
    Other,
}

impl Language {
    pub fn direction(self) -> Option<&'static str> {
        match self {
            Self::Spanish => Some("es-en"),
            Self::English => Some("en-es"),
            Self::Other => None,
        }
    }
}

#[derive(Default)]
pub struct Detector(Option<FastText>);

impl Detector {
    pub fn load(root: &Path) -> anyhow::Result<Self> {
        const FILE: &str = "lid/lid.176.ftz";
        crate::models::check(root, FILE)?;
        Ok(Self(Some(FastText::load(root.join(FILE))?)))
    }

    // Require stronger evidence from a fragment before it can veto a final.
    fn identify(&self, text: &str, threshold: f32) -> Option<Language> {
        if text
            .split_whitespace()
            .filter(|w| w.chars().any(char::is_alphabetic))
            .take(2)
            .count()
            < 2
        {
            return None;
        }
        if let Some(model) = &self.0 {
            let predictions = model.predict(text, 1, threshold).ok()?;
            return Some(match predictions.first()?.label.as_str() {
                "__label__es" => Language::Spanish,
                "__label__en" => Language::English,
                _ => Language::Other,
            });
        }
        // Existing offline installations may predate the language model.
        let info = whatlang::detect(text)?;
        if !info.is_reliable() || text.split_whitespace().count() < 3 {
            return None;
        }
        Some(match info.lang() {
            Lang::Spa => Language::Spanish,
            Lang::Eng => Language::English,
            _ => Language::Other,
        })
    }

    pub fn partial(&self, text: &str) -> Option<Language> {
        self.identify(text, 0.90)
    }

    pub fn resolve(
        &self,
        text: &str,
        earlier: Option<Language>,
        mixed: bool,
    ) -> Result<(&'static str, Option<String>), &'static str> {
        if mixed {
            return Err(tr("Mixed languages · original", "Habla mixta · original"));
        }
        if let Some((route, translated)) = crate::phrases::lookup(text) {
            if earlier.is_some_and(|lang| lang.direction() != Some(route)) {
                return Err(tr("Mixed languages · original", "Habla mixta · original"));
            }
            return Ok((route, Some(translated)));
        }
        self.route(text, earlier).map(|pair| (pair, None))
    }

    pub fn route(
        &self,
        text: &str,
        earlier: Option<Language>,
    ) -> Result<&'static str, &'static str> {
        let lang = self.identify(text, 0.60).ok_or(tr(
            "Language unclear · original",
            "Idioma incierto · original",
        ))?;
        let direction = lang
            .direction()
            .ok_or(tr("Other language · original", "Otro idioma · original"))?;
        let words = text.split_whitespace().collect::<Vec<_>>();
        if earlier.is_some_and(|l| l != lang)
            || words
                .windows(5)
                .any(|w| self.identify(&w.join(" "), 0.85).is_some_and(|l| l != lang))
        {
            return Err(tr("Mixed languages · original", "Habla mixta · original"));
        }
        Ok(direction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check_routes(detector: Detector) {
        for (s, expected) in [
            ("Buenos días a todos, hoy estamos hablando en español y queremos probar los subtítulos.", Some("es-en")),
            ("Good morning everyone. Today we are speaking English and testing the subtitles.", Some("en-es")),
            ("Bonjour à tous, aujourd'hui nous parlons français et nous allons tester les sous titres.", None),
            ("Nós estamos falando português durante a transmissão de hoje.", None),
            ("No", None),
            ("Alex Morgan", None),
            ("Estamos haciendo la prueba del micrófono and now we are going to speak English", None),
        ] {
            assert_eq!(detector.route(s, None).ok(), expected, "{s}");
        }
        assert!(detector
            .route(
                "Today we are speaking English and testing the subtitles.",
                Some(Language::Spanish)
            )
            .is_err());
    }

    #[test]
    fn offline_routes() {
        let detector = Detector::default();
        assert!(detector
            .resolve("hola", Some(Language::English), false)
            .is_err());
        assert!(detector.resolve("hello", None, true).is_err());
        assert_eq!(
            detector.resolve("¡Hola!", None, false),
            Ok(("es-en", Some("Hello!".into())))
        );
        check_routes(detector);
    }

    #[test]
    #[ignore = "requires prepared lid.176.ftz"]
    fn spoken_phrases() -> anyhow::Result<()> {
        let detector = Detector::load(&crate::config::Config::default().models)?;
        for (s, expected) in [
            ("Hola, ¿cómo estás?", Some("es-en")),
            ("Esto es una prueba.", Some("es-en")),
            ("Buenos días.", Some("es-en")),
            ("Muchas gracias.", Some("es-en")),
            ("Can you hear me?", Some("en-es")),
            ("How are you?", Some("en-es")),
            ("Good morning.", Some("en-es")),
            ("Thank you.", Some("en-es")),
            ("Bom dia.", None),
            ("Bonjour à tous.", None),
            ("Come stai?", None),
        ] {
            assert_eq!(detector.route(s, None).ok(), expected, "{s}");
        }
        check_routes(detector);
        Ok(())
    }
}
