//! Whole, final utterances only. A miss goes back to the language detector.
//! Paired entries are reversible. The directional tables avoid reversing aliases.
use std::{collections::HashMap, sync::OnceLock};

const ES_EN: &str = "es-en";
const EN_ES: &str = "en-es";
const LIMIT: usize = 96;

#[derive(Debug, PartialEq, Eq)]
pub enum Match {
    Direct(&'static str, String),
    // Portuguese and Spanish share these expressions. Only earlier evidence of
    // Spanish in this utterance can authorize the shortcut.
    NeedsSpanish(String),
}

pub fn classify(text: &str) -> Option<Match> {
    let mut buffer = [0; LIMIT];
    let (key, suffix) = normalize(text, &mut buffer)?;
    match key {
        "estamos en vivo" | "estamos en directo" if suffix != Some('?') => {
            Some(Match::Direct(ES_EN, render(ES_EN, "We're live", suffix)))
        }
        "se escucha bien" | "se oye bien" if suffix != Some('?') => Some(Match::Direct(
            ES_EN,
            render(ES_EN, "It sounds good", suffix),
        )),
        "hay eco" if suffix != Some('?') => Some(Match::Direct(
            ES_EN,
            render(ES_EN, "There's an echo", suffix),
        )),
        "por favor" => Some(Match::NeedsSpanish(render(ES_EN, "Please", suffix))),
        "de nada" => Some(Match::NeedsSpanish(render(ES_EN, "You're welcome", suffix))),
        _ => {
            let &(route, target) = index().get(key)?;
            Some(Match::Direct(route, render(route, target, suffix)))
        }
    }
}

// Preserve accents and punctuation *inside*
// phrases. Never strip arbitrary words, punctuation, or non-Latin lookalikes.
// The normalized key never needs more UTF-8 bytes than the input.
fn normalize<'a>(text: &str, buffer: &'a mut [u8; LIMIT]) -> Option<(&'a str, Option<char>)> {
    if text.len() > LIMIT {
        return None;
    }
    let text = text.trim();
    let (text, opening) = if let Some(rest) = text.strip_prefix('¿') {
        (rest, Some('?'))
    } else if let Some(rest) = text.strip_prefix('¡') {
        (rest, Some('!'))
    } else {
        (text, None)
    };
    let core = text.trim_end_matches(['!', '?', '.', '…']);
    let tail = &text[core.len()..];
    let suffix = match tail {
        "" => opening,
        "." => opening.or(Some('.')),
        "..." | "…" => Some('…'),
        "!" | "!!" | "!!!" => Some('!'),
        "?" | "??" | "???" | "?!" | "!?" => Some('?'),
        _ => return None,
    };
    let mut chars = core.trim().chars().peekable();
    let mut space = false;
    let mut n = 0;
    let mut words = 1;
    while let Some(raw) = chars.next() {
        if raw.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            words += 1;
            if words > 8 {
                return None;
            }
            buffer[n] = b' ';
            n += 1;
            space = false;
        }
        let mut c = match raw {
            'A'..='Z' => raw.to_ascii_lowercase(),
            'a'..='z' | ',' | '¿' | '\'' => raw,
            '’' | '‘' | 'ʼ' => '\'',
            'á' | 'é' | 'í' | 'ó' | 'ú' | 'ñ' | 'ü' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' | 'Ñ' | 'Ü' => {
                raw.to_lowercase().next()?
            }
            _ => return None,
        };
        // Accept decomposed Spanish accents without accepting plain "si" or Italian "sì".
        if let Some(composed) = match (c, chars.peek()) {
            ('a', Some('\u{301}')) => Some('á'),
            ('e', Some('\u{301}')) => Some('é'),
            ('i', Some('\u{301}')) => Some('í'),
            ('o', Some('\u{301}')) => Some('ó'),
            ('u', Some('\u{301}')) => Some('ú'),
            ('n', Some('\u{303}')) => Some('ñ'),
            ('u', Some('\u{308}')) => Some('ü'),
            _ => None,
        } {
            chars.next();
            c = composed;
        }
        n += c.encode_utf8(&mut buffer[n..]).len();
    }
    if n == 0 {
        return None;
    }
    Some((std::str::from_utf8(&buffer[..n]).ok()?, suffix))
}

fn render(route: &str, target: &str, suffix: Option<char>) -> String {
    // Questions have canonical punctuation even when ASR omits the marks.
    if target.ends_with('?') {
        return target.to_owned();
    }
    let mut output = String::with_capacity(target.len() + 5);
    if route == EN_ES {
        match suffix {
            Some('?') => output.push('¿'),
            Some('!') => output.push('¡'),
            _ => {}
        }
    }
    output.push_str(target);
    output.extend(suffix);
    output
}

type Index = HashMap<String, (&'static str, &'static str)>;

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut map = Index::with_capacity(PAIRS.len() * 2 + FROM_ES.len() + FROM_EN.len());
        let mut insert = |source: &str, route, target| {
            let mut buffer = [0; LIMIT];
            let (key, _) = normalize(source, &mut buffer).expect("invalid phrase in dictionary");
            let prior = map.insert(key.to_owned(), (route, target));
            assert!(prior.is_none(), "conflicting dictionary key {key}");
        };
        for &(es, en) in PAIRS {
            insert(es, ES_EN, en);
            insert(en, EN_ES, es);
        }
        for &(es, en) in FROM_ES {
            insert(es, ES_EN, en);
        }
        for &(en, es) in FROM_EN {
            insert(en, EN_ES, es);
        }
        map
    })
}

// Spanish first. Store ready-to-display text on both sides.
const PAIRS: &[(&str, &str)] = &[
    // Greetings and replies.
    ("Hola", "Hello"),
    ("Hola mundo", "Hello world"),
    ("Hola a todos", "Hello everyone"),
    ("Hola, ¿cómo estás?", "Hello, how are you?"),
    ("Buenos días", "Good morning"),
    ("Buenas tardes", "Good afternoon"),
    ("Buenas noches", "Good night"),
    ("¿Cómo estás?", "How are you?"),
    ("¿Cómo están?", "How are you all?"),
    ("¿Cómo te va?", "How's it going?"),
    ("Estoy bien", "I'm fine"),
    ("Muy bien", "Very well"),
    ("Muchas gracias", "Thank you very much"),
    ("Gracias por venir", "Thanks for coming"),
    ("Gracias por estar aquí", "Thanks for being here"),
    ("Gracias por la ayuda", "Thanks for the help"),
    ("Gracias por avisar", "Thanks for letting me know"),
    ("Gracias a todos", "Thank you all"),
    ("Lo siento", "I'm sorry"),
    ("No hay problema", "No problem"),
    ("Por supuesto", "Of course"),
    ("Sí", "Yes"),
    ("Sí, por favor", "Yes, please"),
    ("No, gracias", "No, thanks"),
    ("De acuerdo", "Agreed"),
    ("No lo sé", "I don't know"),
    ("No entiendo", "I don't understand"),
    ("No te preocupes", "Don't worry"),
    ("¿Qué pasó?", "What happened?"),
    ("¿Qué significa?", "What does it mean?"),
    ("¿Puedes repetirlo?", "Can you repeat that?"),
    ("¿Puedes hablar más despacio?", "Can you speak more slowly?"),
    ("Un momento", "One moment"),
    ("Un segundo", "One second"),
    ("Ya vuelvo", "I'll be right back"),
    ("Ya volví", "I'm back"),
    ("Vamos a empezar", "Let's get started"),
    ("Empecemos", "Let's begin"),
    ("¿Todo listo?", "All set?"),
    ("¿Estás ahí?", "Are you there?"),
    ("Adiós", "Goodbye"),
    ("Hasta luego", "See you later"),
    ("Hasta mañana", "See you tomorrow"),
    ("Nos vemos pronto", "See you soon"),
    ("Cuídate", "Take care"),
    // Microphone, sound and voice checks.
    ("Prueba de sonido", "Sound check"),
    ("Prueba de audio", "Audio test"),
    ("Prueba de micrófono", "Mic check"),
    ("Probando el micrófono", "Testing the microphone"),
    ("Esto es una prueba", "This is a test"),
    ("Uno, dos, tres", "One, two, three"),
    ("¿Me escuchas?", "Can you hear me?"),
    ("¿Me escuchas bien?", "Can you hear me clearly?"),
    ("¿Me escuchas ahora?", "Can you hear me now?"),
    ("¿Todos me escuchan?", "Can everyone hear me?"),
    ("¿Se escucha bien?", "Does it sound good?"),
    ("¿Cómo se escucha?", "How does it sound?"),
    ("¿Cómo me escucho?", "How do I sound?"),
    ("¿Funciona el micrófono?", "Is the mic working?"),
    ("¿Funciona el audio?", "Is the audio working?"),
    ("¿Estoy silenciado?", "Am I muted?"),
    ("¿Hay eco?", "Is there an echo?"),
    ("Te escucho", "I can hear you"),
    ("Te escucho bien", "I can hear you clearly"),
    ("Ahora te escucho", "I can hear you now"),
    ("No te escucho", "I can't hear you"),
    ("No escucho nada", "I can't hear anything"),
    ("Se escucha mal", "It sounds bad"),
    ("Hay mucho ruido", "There's a lot of noise"),
    ("No hay sonido", "There's no sound"),
    ("El audio se corta", "The audio is cutting out"),
    ("No funciona el micrófono", "The mic isn't working"),
    ("Estás en silencio", "You're muted"),
    ("Activa tu micrófono", "Unmute your mic"),
    ("Silencia tu micrófono", "Mute your mic"),
    ("Sube el volumen", "Turn up the volume"),
    ("Baja el volumen", "Turn down the volume"),
    ("Se escucha demasiado fuerte", "Too loud"),
    ("Se escucha demasiado bajo", "Too quiet"),
    // Live broadcasts, shared screens and captions.
    ("Hola, chat", "Hello, chat"),
    ("¿Estamos en vivo?", "Are we live?"),
    ("Estoy en vivo", "I'm live"),
    ("¿Me ves?", "Can you see me?"),
    ("¿Ves mi pantalla?", "Can you see my screen?"),
    ("¿Se ve bien?", "Does it look good?"),
    ("No te veo", "I can't see you"),
    ("Te veo", "I can see you"),
    ("Veo tu pantalla", "I can see your screen"),
    ("No veo tu pantalla", "I can't see your screen"),
    ("No veo nada", "I can't see anything"),
    ("Comparte tu pantalla", "Share your screen"),
    ("Estoy compartiendo mi pantalla", "I'm sharing my screen"),
    ("Enciende la cámara", "Turn on the camera"),
    ("Apaga la cámara", "Turn off the camera"),
    ("Hay retraso", "There's a delay"),
    ("Se congeló la imagen", "The video froze"),
    ("¿Funciona el chat?", "Is the chat working?"),
    ("Escríbelo en el chat", "Type it in the chat"),
    ("¿Ves los subtítulos?", "Can you see the captions?"),
    ("¿Funcionan los subtítulos?", "Are the captions working?"),
    ("Activa los subtítulos", "Turn on captions"),
    ("Desactiva los subtítulos", "Turn off captions"),
    ("Gracias por vernos", "Thanks for watching"),
    ("Gracias por el apoyo", "Thanks for the support"),
    ("Gracias por seguirme", "Thanks for following"),
    ("Volvemos enseguida", "We'll be right back"),
    ("Eso es todo por hoy", "That's all for today"),
];

const FROM_ES: &[(&str, &str)] = &[
    ("Hola, mundo", "Hello world"),
    ("Hola chat", "Hello chat"),
    ("Hola, ¿qué tal?", "Hi, how are you?"),
    ("Hola, ¿cómo están?", "Hello, how are you all?"),
    ("Qué tal", "How are you?"),
    ("Como estas", "How are you?"),
    ("Buenos dias", "Good morning"),
    ("Gracias", "Thanks"),
    ("Mil gracias", "Thanks a lot"),
    ("Muchas gracias a todos", "Thank you all very much"),
    ("Perdón", "Sorry"),
    ("Perdona", "Sorry"),
    ("Claro que sí", "Of course"),
    ("No gracias", "No thanks"),
    ("Sí gracias", "Yes thanks"),
    ("Sí, gracias", "Yes, thanks"),
    ("Nos vemos", "See you"),
    ("Adios", "Goodbye"),
    ("Hasta pronto", "See you soon"),
    ("Todo bien", "All good"),
    ("Ya estoy aquí", "I'm here now"),
    ("No sé", "I don't know"),
    ("¿Puedes repetir?", "Can you repeat that?"),
    ("¿Puedes repetir eso?", "Can you repeat that?"),
    ("Probando", "Testing"),
    ("Probando, probando", "Testing, testing"),
    ("Probando uno dos tres", "Testing one two three"),
    ("Probando, uno, dos, tres", "Testing, one, two, three"),
    ("Uno dos tres", "One two three"),
    ("Prueba de micro", "Mic check"),
    ("Prueba de microfono", "Mic check"),
    ("¿Me oyen?", "Can you hear me?"),
    ("¿Me oyes?", "Can you hear me?"),
    ("¿Me escuchan?", "Can you hear me?"),
    ("¿Me escuchan bien?", "Can you hear me clearly?"),
    ("¿Me oyen bien?", "Can you hear me clearly?"),
    ("¿Me escuchan ahora?", "Can you hear me now?"),
    ("¿Ahora me escuchas?", "Can you hear me now?"),
    ("¿Ahora me escuchan?", "Can you hear me now?"),
    ("¿Se escucha?", "Can you hear it?"),
    ("¿Se oye bien?", "Does it sound good?"),
    ("Te oigo", "I can hear you"),
    ("No te oigo", "I can't hear you"),
    ("Sí, te escucho", "Yes, I can hear you"),
    ("Se oye mal", "It sounds bad"),
    ("No se escucha nada", "There's no sound"),
    ("No hay audio", "There's no audio"),
    ("Se corta el audio", "The audio is cutting out"),
    ("Se corta tu voz", "Your voice is cutting out"),
    ("¿Estamos en directo?", "Are we live?"),
    ("¿Me ven?", "Can you see me?"),
    ("¿Ven mi pantalla?", "Can you see my screen?"),
    ("¿Pueden ver mi pantalla?", "Can you see my screen?"),
    ("¿Pueden escucharme?", "Can you hear me?"),
    ("¿Pueden oírme?", "Can you hear me?"),
    ("Gracias por acompañarnos", "Thanks for joining us"),
];

const FROM_EN: &[(&str, &str)] = &[
    ("Hi", "Hola"),
    ("Hey", "Hola"),
    ("Hello, world", "Hola mundo"),
    ("Hello chat", "Hola chat"),
    ("Hi, chat", "Hola, chat"),
    ("Hi everyone", "Hola a todos"),
    ("Hi, everyone", "Hola a todos"),
    ("Hello, everyone", "Hola a todos"),
    ("Hey everyone", "Hola a todos"),
    ("Hi, how are you?", "Hola, ¿cómo estás?"),
    ("Good evening", "Buenas noches"),
    ("Thank you", "Gracias"),
    ("Thanks", "Gracias"),
    ("Thanks a lot", "Muchas gracias"),
    ("Thank you so much", "Muchas gracias"),
    ("You're welcome", "De nada"),
    ("Please", "Por favor"),
    ("Sorry", "Lo siento"),
    ("Yeah", "Sí"),
    ("Yep", "Sí"),
    ("Yes please", "Sí, por favor"),
    ("No thanks", "No, gracias"),
    ("Bye", "Adiós"),
    ("See you", "Hasta luego"),
    ("Just a second", "Un segundo"),
    ("I am back", "Ya volví"),
    ("Let's start", "Empecemos"),
    ("Let's go", "Vamos"),
    ("I don't get it", "No lo entiendo"),
    ("Could you repeat that?", "¿Puedes repetirlo?"),
    ("Say that again", "Repítelo"),
    ("Testing", "Probando"),
    ("Testing, testing", "Probando, probando"),
    ("One two three", "Uno dos tres"),
    ("Testing one two three", "Probando uno dos tres"),
    ("Testing, one, two, three", "Probando, uno, dos, tres"),
    ("Microphone test", "Prueba de micrófono"),
    ("Microphone check", "Prueba de micrófono"),
    ("Mic test", "Prueba de micrófono"),
    ("Audio check", "Prueba de audio"),
    ("Can you hear me okay?", "¿Me escuchas bien?"),
    ("Can you hear me well?", "¿Me escuchas bien?"),
    ("Can anybody hear me?", "¿Alguien me escucha?"),
    ("Yes, I can hear you", "Sí, te escucho"),
    ("I cannot hear you", "No te escucho"),
    ("I can't hear", "No oigo"),
    ("Loud and clear", "Alto y claro"),
    ("Sounds good", "Suena bien"),
    ("There's an echo", "Hay eco"),
    ("It sounds good", "Se escucha bien"),
    ("No sound", "No hay sonido"),
    ("No audio", "No hay audio"),
    ("There's no audio", "No hay audio"),
    ("Your mic is muted", "Tu micrófono está silenciado"),
    ("You're cutting out", "Se corta tu voz"),
    ("Your voice is cutting out", "Se corta tu voz"),
    ("We're live", "Estamos en directo"),
    ("We are live", "Estamos en directo"),
    ("Can everyone see my screen?", "¿Todos ven mi pantalla?"),
    ("Can you see the subtitles?", "¿Ves los subtítulos?"),
    ("Turn on subtitles", "Activa los subtítulos"),
    ("Turn off subtitles", "Desactiva los subtítulos"),
    ("Thanks for joining us", "Gracias por acompañarnos"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(text: &str) -> Option<(&'static str, String)> {
        match classify(text)? {
            Match::Direct(route, translated) => Some((route, translated)),
            Match::NeedsSpanish(_) => None,
        }
    }

    #[test]
    fn entire_dictionary_roundtrips_without_collisions() {
        let count = PAIRS.len() * 2 + FROM_ES.len() + FROM_EN.len();
        assert_eq!(index().len(), count);
        for &(es, en) in PAIRS {
            assert_eq!(lookup(es), Some((ES_EN, en.to_owned())), "{es}");
            assert_eq!(lookup(en), Some((EN_ES, es.to_owned())), "{en}");
        }
        for (route, aliases) in [(ES_EN, FROM_ES), (EN_ES, FROM_EN)] {
            for &(source, target) in aliases {
                assert_eq!(lookup(source), Some((route, target.to_owned())), "{source}");
            }
        }
    }

    #[test]
    fn case_spacing_accents_and_punctuation() {
        for (source, route, expected) in [
            ("¡HOLA!", ES_EN, "Hello!"),
            (" Hello. ", EN_ES, "Hola."),
            ("HOLA   mundo", ES_EN, "Hello world"),
            ("¿Me escuchas?", ES_EN, "Can you hear me?"),
            ("Thank you!", EN_ES, "¡Gracias!"),
            ("Sí.", ES_EN, "Yes."),
            ("How are you?", EN_ES, "¿Cómo estás?"),
            ("¿ME OYEN?", ES_EN, "Can you hear me?"),
            ("CAN\tYOU\u{a0}HEAR ME", EN_ES, "¿Me escuchas?"),
            ("Me escuchan ahora.", ES_EN, "Can you hear me now?"),
            ("I CAN’T HEAR YOU!", EN_ES, "¡No te escucho!"),
            ("I can hear you.", EN_ES, "Te escucho."),
            ("Te escucho.", ES_EN, "I can hear you."),
            ("BuenOS DI\u{301}as", ES_EN, "Good morning"),
            ("HASTA MAN\u{303}ANA…", ES_EN, "See you tomorrow…"),
            ("Hello???", EN_ES, "¿Hola?"),
            ("thanks...", EN_ES, "Gracias…"),
            ("¿Estamos en vivo?", ES_EN, "Are we live?"),
            ("Estamos en vivo.", ES_EN, "We're live."),
            ("Se escucha bien.", ES_EN, "It sounds good."),
            ("¿Se escucha bien?", ES_EN, "Does it sound good?"),
            ("Se oye bien.", ES_EN, "It sounds good."),
            ("Hay eco.", ES_EN, "There's an echo."),
            ("¿Hay eco?", ES_EN, "Is there an echo?"),
            ("Estamos en directo!", ES_EN, "We're live!"),
            (
                "Testing, one, two, three!",
                EN_ES,
                "¡Probando, uno, dos, tres!",
            ),
        ] {
            assert_eq!(
                lookup(source),
                Some((route, expected.to_owned())),
                "{source}"
            );
        }
    }

    #[test]
    fn ambiguous_portuguese_is_never_direct() {
        for (source, expected) in [
            ("De nada.", "You're welcome."),
            ("POR FAVOR!", "Please!"),
            (" de   nada ", "You're welcome"),
        ] {
            assert_eq!(lookup(source), None);
            assert_eq!(classify(source), Some(Match::NeedsSpanish(expected.into())));
        }
    }

    #[test]
    fn no_partial_or_ambiguous_matches() {
        for text in [
            "",
            " ",
            "?",
            "No.",
            "Si",
            "SÌ",
            "si\u{300}",
            "OK",
            "audio",
            "chat",
            "test",
            "stream",
            "bien",
            "claro",
            "Hola 2",
            "Hi5",
            "Hi-Fi",
            "hi-fi",
            "Hello 2",
            "Hello bonjour",
            "Bonjour",
            "Hallo",
            "Olá",
            "Bom dia",
            "Alex Morgan",
            "Hola, Alex",
            "Hi, Jill",
            "Hello. Hello.",
            "No! Thanks",
            "Hola, how are you?",
            "Hello español",
            "can you hear me twice",
            "I can hear you too",
            "Hеllo",
            "Ηello",
            "hey\0",
            "¿H?ola?",
            "Hi😀",
            "hi....",
            "1 2 3",
        ] {
            assert_eq!(classify(text), None, "{text}");
        }
        assert_eq!(classify(&format!("{}hola", " ".repeat(LIMIT))), None);
        assert_eq!(classify(&"Á".repeat(LIMIT / 2)), None);
    }
}
