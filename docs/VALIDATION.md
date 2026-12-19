# Validation and acceptance

Use this checklist to test changes. The [validation report](RESULTS.md) records observations, the [platform matrix](BACKENDS.md#compatibility-matrix) lists configurations and the [performance report](PERFORMANCE.md) gives reproducible timing commands.

## Quick checks

1. Run the [workspace checks](../CONTRIBUTING.md#local-checks). Record skipped tests separately from passed tests.
2. In the extracted SDK, run `./bin/timed` and the [C sample](LIBRARY.md#c-abi-v1). Confirm that the old text disappears after a replacement, clear and expiry.
3. In the GTK client, press **Alt+P** before opening a microphone. Save a display edit, reload the profile and check that the preview moves to the intended output.
4. With prepared models, run the [file replays](PERFORMANCE.md#reproduce). Assert the reported backend before comparing timings. A Vulkan request can fall back to CPU.
5. For short speech, compare the original, language decision and displayed result separately. A correctly routed negation can still invert the meaning.

## Passive surface tests

Use a private display with an independent client beneath the actual overlay. Check delivery of pointer press/release, hover, scrolling, drag, keyboard entry, touch and tablet events at coordinates occupied by glyphs and transparent pixels. Check focus owner before and after map/update/close. Test rapid create/destroy and resize. Verify no input region ever becomes nonempty, including first commit and error paths. Assert absence from taskbar/switcher where platform guarantees apply, unchanged work area, and correct transparency over contrasting backgrounds. Verify compositor fullscreen behavior per platform and retain logs and screenshots with system versions. Test virtual desktops, lock/unlock, hotplug, monitor rotation, mixed scales 100/125/150/200%, multi-monitor and absent compositor/protocol. Use a controlled nested compositor first; real desktop checks matter for actual touch and focus behavior.

## Rendering tests

Compare deterministic pixel outputs with fixed font versions for multilingual text, combining characters, wrapping, bidi, emoji, outline/shadow, transparency, background, fractional scale and content shrink. Validate that clear, TTL and hide remove old pixels, including when no further updates occur. Exercise memory limits, invalid UTF-8 via FFI, long text, oversized dimensions, repeated commands, buffer release delays, close and output loss.

## Live pipeline tests

| Case | Expected |
| --- | --- |
| ES and EN utterances, alternating | Correct direction with the source available in bilingual mode |
| Portuguese, French, German and remaining supported languages | Original text unless ES/EN is positively identified |
| Short ambiguous utterances, names, silence, Maltese and out-of-model speech | Unknown/uncertain remains original where a transcript exists |
| Mixed ES/EN, ES/PT, EN/FR | Keep original on conflicting language evidence |
| Duplicate final, changed partial, lost/out-of-order frame | No stale or duplicated caption |
| Translation response after TTL/reconnect/clear | Discard response |
| Inference error, microphone loss, translation failure | Renderer survives and original fallback works |
| Model corruption, missing model, offline startup | Actionable status; independent original subtitle path |
| Long continuous speech, background noise, overlapping speakers | Record recognition and routing errors; no capture deadlock |

### Restart and failure cases

| Transition | Check |
| --- | --- |
| Start while models are loading | A synthetic phrase sent immediately after the recording stream opens reaches the selected mode |
| Stop with a full audio queue | The sound server releases the recording stream. No retired session updates the display |
| Restart within 20 seconds | Compatible models can be reused. No previous caption, partial evidence or VAD state returns |
| Stop and wait past expiry | The private GPU worker exits and the next start reloads the models |
| Lose the GPU worker during capture | The same utterance is retried in CPU mode. A later restart probes Vulkan again |
| Edit the profile externally | Valid edits apply live. Malformed TOML preserves the last accepted values and blocks a conflicting save |

Use fake adapters to assert all routing and ordering invariants deterministically. Then use licensed or consented recordings with multilingual ground truth. Keep calibration and evaluation corpora separate. Include speech with similar languages (Portuguese/Galician where feasible), accents, code switching, proper nouns and ambiguous short replies. Report WER/CER, language confusion matrix, ES/EN precision/recall, false-translation rate among other languages, unknown rate, direction accuracy, and translation quality via paired human review and optionally BLEU/chrF. Prioritize minimizing false translations and report coverage tradeoffs. Require zero unintended translations in deterministic policy fixtures.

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
