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
        // A shared phrase cannot serve as its own disambiguating evidence.
        use crate::phrases::Match;
        let hit = crate::phrases::classify(text);
        if matches!(hit, Some(Match::NeedsSpanish(_))) {
            return None;
        }
        let lang = self.identify(text, 0.90)?;
        // An unaccented greeting may be mistaken for a different language.
        // Inconclusive partials should neither authorize nor veto a final.
        if matches!(hit, Some(Match::Direct(route, _)) if Some(route) != lang.direction()) {
            return None;
        }
        Some(lang)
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
        if let Some(hit) = crate::phrases::classify(text) {
            use crate::phrases::Match;
            let (route, translated) = match hit {
                Match::Direct(route, text) => (route, text),
                Match::NeedsSpanish(text) if earlier == Some(Language::Spanish) => ("es-en", text),
                Match::NeedsSpanish(_) => {
                    return Err(tr(
                        "Language unclear · original",
                        "Idioma incierto · original",
                    ))
                }
            };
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

    const ES: &str =
        "Buenos días a todos, hoy estamos hablando en español y queremos probar los subtítulos.";
    const EN: &str =
        "Good morning everyone. Today we are speaking English and testing the subtitles.";
    const FR: &str =
        "Bonjour à tous, aujourd'hui nous parlons français et nous allons tester les sous titres.";

    // Exercise the worker's final decision with the same transcripts on both
    // detectors. A route alone would miss regressions that bypass the dictionary.
    fn check_routes(detector: Detector) {
        let spanish = detector.partial(ES);
        let english = detector.partial(EN);
        let other = detector.partial(FR);
        assert!(spanish == Some(Language::Spanish));
        assert!(english == Some(Language::English));
        assert!(other == Some(Language::Other));
        for word in ["Hola", "Hello", "Sí", "No"] {
            assert!(detector.partial(word).is_none(), "{word}");
        }

        // Alternate independent utterances, then replay each as a final after
        // matching, conflicting and mixed fragments of the same utterance.
        for (text, route, translation) in [
            ("¡HOLA!", "es-en", "Hello!"),
            ("Can you hear me?", "en-es", "¿Me escuchas?"),
            ("Te escucho.", "es-en", "I can hear you."),
            ("I can hear you.", "en-es", "Te escucho."),
            ("¿Me escuchan?", "es-en", "Can you hear me?"),
            ("  THANK   YOU! ", "en-es", "¡Gracias!"),
            ("Sí.", "es-en", "Yes."),
            ("You’re welcome.", "en-es", "De nada."),
            ("Como estas", "es-en", "How are you?"),
            ("I can't hear you.", "en-es", "No te escucho."),
            ("Buenos dias", "es-en", "Good morning"),
            ("Are we live?", "en-es", "¿Estamos en vivo?"),
        ] {
            let (same, opposite) = if route == "es-en" {
                (spanish, english)
            } else {
                (english, spanish)
            };
            // Without accents, fastText alone can misclassify an identical
            // partial ("Como estas" as Esperanto, "Buenos dias" as Portuguese).
            for earlier in [None, same, detector.partial(text)] {
                assert_eq!(
                    detector.resolve(text, earlier, false),
                    Ok((route, Some(translation.into()))),
                    "{text}"
                );
            }
            for earlier in [opposite, other] {
                assert!(detector.resolve(text, earlier, false).is_err(), "{text}");
            }
            assert!(detector.resolve(text, same, true).is_err(), "{text}");
        }

        // These complete replies are also Portuguese. Even a confident
        // Spanish prediction on the final alone must not override ambiguity.
        for (text, translation) in [
            ("de nada", "You're welcome"),
            ("De nada.", "You're welcome."),
            ("por favor", "Please"),
            ("¡POR   FAVOR!", "Please!"),
        ] {
            // A repeated partial must not supply its own Spanish evidence.
            assert!(detector.partial(text).is_none(), "{text}");
            for earlier in [None, english, other] {
                assert!(detector.resolve(text, earlier, false).is_err(), "{text}");
            }
            assert_eq!(
                detector.resolve(text, spanish, false),
                Ok(("es-en", Some(translation.into()))),
                "{text}"
            );
            assert!(detector.resolve(text, spanish, true).is_err(), "{text}");
        }

        // A greeting prefix must leave the full sentence to the translator.
        for (text, route, opposite) in [(ES, "es-en", english), (EN, "en-es", spanish)] {
            assert_eq!(detector.resolve(text, None, false), Ok((route, None)));
            assert!(detector.resolve(text, opposite, false).is_err());
        }
        for text in [
            "",
            "…?!",
            "No.",
            "Si",
            "Sì",
            "OK!",
            "Hi-Fi",
            "Hi5",
            "H\u{435}llo", // Cyrillic е
            "hola@example.com",
            "Hello, 123!",
            "Alex Morgan",
            "Hi, Jill",
            "Hola, hello.",
            "Hello bonjour",
            "Estamos haciendo la prueba del micrófono and now we are going to speak English",
            FR,
            "Ça va ?",
            "Olá",
            "Bom dia.",
            "Nós estamos falando português durante a transmissão de hoje.",
            "Grazie mille.",
            "Hallo Welt!",
            "Dzień dobry!",
            "Привет, мир!",
            "こんにちは 世界。",
            "مرحبا بالعالم.",
        ] {
            assert!(detector.resolve(text, None, false).is_err(), "{text:?}");
        }
    }

    #[test]
    fn offline_routes() {
        check_routes(Detector::default());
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
