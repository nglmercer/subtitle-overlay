"""Exercise Fluid with synthetic phrases, ambiguous inputs and language switches."""

import asyncio
import json
import sys
import tempfile
import wave
from pathlib import Path

import numpy as np
from evaluate import evaluate
from fixture import synthesize

# One original sentence for each model language. Codes used for synthesis may
# include regional variants, whereas the protocol only returns a language.
phrases = {
    "bg": "Утре сутрин ще отидем на пазара за пресни плодове.",
    "hr": "Sutra ujutro idemo na tržnicu kupiti svježe voće.",
    "cs": "Zítra ráno půjdeme na trh koupit čerstvé ovoce.",
    "da": "I morgen tidlig skal vi på markedet for at købe frisk frugt.",
    "nl": "Morgenochtend gaan we naar de markt om vers fruit te kopen.",
    "en-gb": "Tomorrow morning we are going to the market to buy fresh fruit.",
    "et": "Homme hommikul läheme turule värskeid puuvilju ostma.",
    "fi": "Huomenna aamulla menemme torille ostamaan tuoreita hedelmiä.",
    "fr-fr": "Demain matin nous irons au marché pour acheter des fruits frais.",
    "de": "Morgen früh gehen wir auf den Markt und kaufen frisches Obst.",
    "el": "Αύριο το πρωί θα πάμε στην αγορά για να αγοράσουμε φρέσκα φρούτα.",
    "hu": "Holnap reggel elmegyünk a piacra friss gyümölcsöt venni.",
    "it": "Domani mattina andremo al mercato per comprare della frutta fresca.",
    "lv": "Rīt no rīta mēs iesim uz tirgu pirkt svaigus augļus.",
    "lt": "Rytoj ryte eisime į turgų pirkti šviežių vaisių.",
    "mt": "Għada filgħodu se mmorru s-suq biex nixtru frott frisk.",
    "pl": "Jutro rano pójdziemy na targ kupić świeże owoce.",
    "pt-br": "Amanhã de manhã vamos ao mercado para comprar frutas frescas.",
    "ro": "Mâine dimineață mergem la piață să cumpărăm fructe proaspete.",
    "sk": "Zajtra ráno pôjdeme na trh kúpiť čerstvé ovocie.",
    "sl": "Jutri zjutraj bomo šli na tržnico kupit sveže sadje.",
    "es-419": "Mañana temprano iremos al mercado para comprar fruta fresca.",
    "sv": "I morgon bitti ska vi gå till marknaden för att köpa färsk frukt.",
    "ru": "Завтра утром мы пойдём на рынок за свежими фруктами.",
    "uk": "Завтра вранці ми підемо на ринок купити свіжі фрукти.",
}

extra = {
    "short": [("es", "Sí.")],
    "name": [("en-us", "Alex Morgan.")],
    "tr": [("tr", "Yarın sabah taze meyve almak için pazara gideceğiz.")],
    "mixed-es-en": [
        ("es", "Si puedes escucharme ahora"),
        ("en-us", "please send me a message in the chat."),
    ],
    "mixed-es-pt": [
        ("es", "Estamos probando el sonido en directo"),
        ("pt-br", "obrigado por acompanhar a nossa transmissão."),
    ],
    "mixed-en-fr": [
        ("en-us", "We are starting the recording now"),
        ("fr-fr", "merci de rester avec nous ce matin."),
    ],
    "silence": [],
}


def write(folder, label, parts):
    path = folder / ("case-" + label + ".wav")
    with wave.open(str(path), "wb") as out:
        out.setparams((1, 2, 16000, 0, "NONE", "not compressed"))
        for voice, text in parts:
            signal = np.frombuffer(synthesize(voice, text, folder), dtype="<i2")
            edges = np.flatnonzero(np.abs(signal.astype(float)) > 200)
            assert len(edges), voice
            out.writeframes(signal[max(0, edges[0] - 400) : edges[-1] + 401].tobytes())
        out.writeframes(bytes(64000))
    return {
        "file": path.name,
        "lang": label,
        "text": " ".join(text for _, text in parts),
    }


async def main(engine):
    with tempfile.TemporaryDirectory(dir="target") as tmp:
        folder = Path(tmp)
        for name, cases in [
            ("language", {v.split("-")[0]: [(v, text)] for v, text in phrases.items()}),
            ("challenge", extra),
        ]:
            print(name, len(cases), flush=True)
            manifest = [write(folder, label, parts) for label, parts in cases.items()]
            (folder / "manifest.json").write_text(json.dumps(manifest))
            await evaluate(folder, engine)


if __name__ == "__main__":
    asyncio.run(main(Path(sys.argv[1])))
