//! Exact, whole-utterance shortcuts. Never infer language from part of a sentence.
//! Retain accents and avoid shared tokens such as "no", "ok" or "si".
pub fn lookup(text: &str) -> Option<(&'static str, String)> {
    if text.len() > 64 || text.split_whitespace().count() > 3 {
        return None;
    }
    let text = text.trim();
    let key = text
        .trim_matches(['¿', '¡', '!', '?', '.', '…'])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let (route, phrase) = match key.as_str() {
        "hola" => ("es-en", "Hello"),
        "hola mundo" | "hola, mundo" => ("es-en", "Hello world"),
        "buenos días" | "buenos dias" => ("es-en", "Good morning"),
        "buenas tardes" => ("es-en", "Good afternoon"),
        "buenas noches" => ("es-en", "Good night"),
        "gracias" => ("es-en", "Thanks"),
        "muchas gracias" => ("es-en", "Thank you very much"),
        "de nada" => ("es-en", "You're welcome"),
        "por favor" => ("es-en", "Please"),
        "adiós" | "adios" => ("es-en", "Goodbye"),
        "hasta luego" => ("es-en", "See you later"),
        "hasta mañana" => ("es-en", "See you tomorrow"),
        "perdón" | "lo siento" => ("es-en", "Sorry"),
        "sí" => ("es-en", "Yes"),
        "claro que sí" => ("es-en", "Of course"),
        "qué tal" | "cómo estás" => ("es-en", "How are you"),
        "muy bien" => ("es-en", "Very well"),
        "me escuchas" => ("es-en", "Can you hear me"),
        "hello" | "hi" | "hey" => ("en-es", "Hola"),
        "hello world" | "hello, world" => ("en-es", "Hola mundo"),
        "good morning" => ("en-es", "Buenos días"),
        "good afternoon" => ("en-es", "Buenas tardes"),
        "good evening" | "good night" => ("en-es", "Buenas noches"),
        "thanks" | "thank you" => ("en-es", "Gracias"),
        "thanks a lot" => ("en-es", "Muchas gracias"),
        "you're welcome" | "you’re welcome" => ("en-es", "De nada"),
        "please" => ("en-es", "Por favor"),
        "goodbye" | "bye" => ("en-es", "Adiós"),
        "see you" | "see you later" => ("en-es", "Hasta luego"),
        "see you tomorrow" => ("en-es", "Hasta mañana"),
        "sorry" => ("en-es", "Lo siento"),
        "yes" | "yeah" | "yep" => ("en-es", "Sí"),
        "of course" => ("en-es", "Por supuesto"),
        "how are you" => ("en-es", "Cómo estás"),
        "very well" => ("en-es", "Muy bien"),
        "hello everyone" => ("en-es", "Hola a todos"),
        _ => return None,
    };
    let suffix = text
        .chars()
        .last()
        .filter(|c| matches!(c, '?' | '!' | '.' | '…'));
    let prefix = match (route, suffix) {
        ("en-es", Some('?')) => "¿",
        ("en-es", Some('!')) => "¡",
        _ => "",
    };
    let mut output = format!("{prefix}{phrase}");
    output.extend(suffix);
    Some((route, output))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_utterances() {
        for (text, direction, translated) in [
            ("¡HOLA!", "es-en", "Hello!"),
            (" Hello. ", "en-es", "Hola."),
            ("HOLA   mundo", "es-en", "Hello world"),
            ("¿Me escuchas?", "es-en", "Can you hear me?"),
            ("Thank you!", "en-es", "¡Gracias!"),
            ("Sí.", "es-en", "Yes."),
            ("How are you?", "en-es", "¿Cómo estás?"),
        ] {
            assert_eq!(lookup(text), Some((direction, translated.into())));
        }
        for text in [
            "No.",
            "Si",
            "OK",
            "Olá",
            "Bonjour",
            "Hallo",
            "Hello bonjour",
            "Hola 2",
            "Alex Morgan",
            "Hi, Jill",
            "",
        ] {
            assert_eq!(lookup(text), None);
        }
    }
}
