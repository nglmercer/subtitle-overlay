# Advanced example — live multilingual captions

A standalone Linux application that reads a microphone, transcribes with Fluid Speech Pro, identifies languages, translates Spanish to English or English to Spanish, and renders live captions using the native overlay library. All inference is local after installation. OBS is optional.

## User experience

Start with the default microphone and select the monitor and display mode. In bilingual mode the source transcript occupies the first row and the translation the second. Translation-only mode displays the translated ES/EN text when available and the source text while pending or for unsupported/uncertain languages. Original-only mode never starts translation. For example:

| Spoken language | Original | Translation row |
| --- | --- | --- |
| Spanish | Hola, ¿cómo estás? | Hello, how are you? |
| English | I am working today. | Hoy estoy trabajando. |
| Portuguese | Hoje está um dia bonito. | omitted |
| French | Bonjour, tout le monde. | omitted |
| Unknown or ambiguous | Transcript as received | omitted |

Examples are illustrative, not model outputs. No keyboard/mouse interaction occurs on the overlay. Controls are in a separate CLI or future control application.

## Pipeline

```mermaid
flowchart LR
    A[Microphone] --> B[PCM mono 16 kHz]
    B --> C[Fluid Caption Engine]
    C --> D[Original partial / final]
    D --> E[Renderer]
    D --> F[Language policy]
    F -->|ES| G[ES to EN]
    F -->|EN| H[EN to ES]
    F -->|Other or uncertain| E
    G --> I[Revision-aware bilingual state]
    H --> I
    I --> E
```

### Audio and service integration

Choose a Linux capture backend after testing CPAL/PipeWire/PulseAudio compatibility; offer file input for deterministic tests and explicit device selection. Capture callback writes only to bounded queue. Worker resamples/downmixes to finite little-endian float32 mono 16 kHz (clamped to [-1, 1]). Send continuous frames to Fluid Captions WebSocket /audio?source=mic; receive /events before feeding audio. Report capture overruns and restart source generation after material gaps. Never request audio merely to initialize the overlay library.

Prefer connecting to an existing loopback engine; alternatively supervise a pinned Fluid Captions engine using Bun and its setup scripts. Check /health, hello protocol version 1 and source events. A managed engine is owned only by the example process; don't stop an externally supplied engine. Use a dedicated source ID or filter a user-selected source. On reconnect create a new connection generation and clear stale partial captions.

### Language routing

Fluid Speech Pro internally recognizes language to transcribe but does not export a reliable language identifier through its existing ABI. Fluid Captions uses ELD on recognized words. Keep allowedLangs=null in multilingual mode so other languages can win. Do not set --langs es,en for this use case. Translation destinations are ES and EN only. Classify by full-text and multi-language spans, and require calibrated evidence for reliable ES/EN. An ES/EN-only secondary classifier may refine an already bilingual candidate; it must never override an unknown or third-language decision. Do not interpret langConf as a calibrated probability (mixed segments report language share). See docs/MODELS.md for detector limitations and qualification work.

| Routing decision | Action |
| --- | --- |
| reliable ES | ES → EN |
| reliable EN | EN → ES |
| reliable other | original only |
| und, short ambiguous, conflicting evidence, or unreliable | original only |
| mixed, all spans reliable | translate eligible contiguous ES/EN spans independently; preserve other spans verbatim |
| mixed with uncertain boundaries | original only for unsafe spans or entire segment |

For mixed output label each translated span with its destination language if necessary; keep the original row intact. A Spanish target row and an English target row may contain different spans depending on source direction; default mixed display shows the translated/preserved sequence in spoken order. Translation requires real validated test cases for mixed sentences and should initially be disabled for mixed segments until reliable span confidence is available.

### Partials, finals and ordering

Maintain keyed caption records (connection generation, source, segment ID); assign increasing revisions locally for changed events. Display original partial updates immediately. Default translation submits finals only; optional experimental stable-prefix translation waits for sustained stable words and suppresses frequent updates. Final replaces partial, duplicate finals are idempotent, and late partials cannot overwrite a final. Submit jobs with key, revision, source hash, direction and target. Apply only if all match current state and TTL is still valid. A late result may update its own still-visible row; it cannot replace newer captions. Clear and hide cancel pending visual updates. Expired jobs are dropped. Use a bounded latest-work scheduler with per-direction warm workers and a deadline; maintain final ordering and never block the capture path. On ASR loss, keep final rows until expiry and clear partials. When MT fails, show original and emit an asynchronous status.

## Proposed CLI

```sh
live-captions --mic default --mode bilingual --model tiny --backend auto --monitor all
live-captions --engine ws://127.0.0.1:8765/events --source mic --mode translation
live-captions --file ./fixture.wav --mode bilingual --model small
```

Proposed options: --mode original|translation|bilingual, --model tiny|small|base, --engine URL, --source, --mic/--file, --backend auto|x11|wayland|gnome, --monitor, --font-size, --margin, --ttl-ms, --partials, --translate-stable-prefix (experimental), --metrics. Device permission is obtained through the normal system mechanism. No transcript or raw audio is persisted by default.

## Completion criteria

Demonstrate speech in Spanish then English followed by another supported language, mixed and ambiguous inputs, both translation directions, original preservation on translation outage, immediate partials, correct reconnect behavior and no event interception. Verify with real microphone and deterministic recordings, on X11 and a supported Wayland compositor. See [validation](../../docs/VALIDATION.md).
