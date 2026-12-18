# Validation and acceptance

The specifications are unimplemented. Every result below describes a required test, not an observed pass.

## Passive surface tests

Use independent test clients beneath the actual overlay and assert delivery of pointer press/release, hover, scrolling, drag, keyboard entry, touch and tablet events at coordinates occupied by glyphs and transparent pixels. Check focus owner before and after map/update/close. Test rapid create/destroy and resize. Verify no input region ever becomes nonempty, including first commit and error paths. Assert absence from taskbar/switcher where platform guarantees apply, unchanged work area, and correct transparency over contrasting backgrounds. Verify compositor fullscreen behavior per platform and retain logs and screenshots with system versions. Test virtual desktops, lock/unlock, hotplug, monitor rotation, mixed scales 100/125/150/200%, multi-monitor and absent compositor/protocol. Use a controlled nested compositor first; real desktop checks matter for actual touch and focus behavior.

## Rendering tests

Compare deterministic pixel outputs with fixed font versions for multilingual text, combining characters, wrapping, bidi, emoji, outline/shadow, transparency, background, fractional scale and content shrink. Validate that clear, TTL and hide remove old pixels, including when no further updates occur. Exercise memory limits, invalid UTF-8 via FFI, long text, oversized dimensions, repeated commands, buffer release delays, close and output loss.

## Live pipeline tests

| Case | Expected |
| --- | --- |
| ES and EN utterances, alternating | Correct direction; source retained |
| Portuguese, French, German and remaining supported languages | Original text; no translation request unless positively identified ES/EN |
| Short ambiguous utterances, names, silence, Maltese and out-of-model speech | Unknown/uncertain remains original where a transcript exists |
| Mixed ES/EN, ES/PT, EN/FR | Original preserved; translate only reliable eligible spans when enabled |
| Duplicate final, changed partial, lost/out-of-order frame | No stale or duplicated caption |
| Translation response after TTL/reconnect/clear | Discard response |
| Engine crash, microphone loss, MT timeout/worker crash | Renderer survives and original fallback works |
| Model corruption, missing model, offline startup | Actionable status; independent original subtitle path |
| Long continuous speech, background noise, overlapping speakers | Record recognition and routing errors; no capture deadlock |

Use fake adapters to assert all routing and ordering invariants deterministically. Then use licensed or consented recordings with multilingual ground truth. Keep calibration and evaluation corpora separate. Include speech with similar languages (Portuguese/Galician where feasible), accents, code switching, proper nouns and ambiguous short replies. Report WER/CER, language confusion matrix, ES/EN precision/recall, false-translation rate among other languages, unknown rate, direction accuracy, and translation quality via paired human review and optionally BLEU/chrF. Establish measured acceptance thresholds during Phase 0; prioritize minimizing false translations and report coverage tradeoffs. Require zero unintended translations in deterministic policy fixtures.

## Performance targets (provisional)

| Metric | Target |
| --- | --- |
| Overlay update to submission, p95 | < 16 ms for standard text |
| Idle CPU | < 1% of a logical CPU on reference device |
| Overlay-only RSS | < 60 MiB, report font cache separately |
| First partial | p95 < 1.8 s after speech starts |
| Final transcript | p95 < 1.2 s after end of speech |
| Warm Tiny MT | p95 < 500 ms from final event to result |
| Final bilingual display | p95 < 2 s after speech ends |

Record hardware, compositor, resolution/scaling, model revisions, thread counts and cold/warm conditions. Instrument capture, VAD, ASR partial/final, LID, MT queue, decode, render submit and compositor presentation where available. Use monotonic timestamps and distinguish audio time from wall-clock. Measure CPU/GPU/RSS, queue drops, model load, and frame timing during an hour-long session and simultaneous GPU workload. Targets guide optimization and may be revised from measured baselines with rationale. Do not infer performance from upstream model benchmarks alone.
