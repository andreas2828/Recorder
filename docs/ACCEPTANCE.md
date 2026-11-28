# Recorder verification

## Automated scope

The standalone suite retains recording lifecycle, immutable request/resource identity, capture geometry/target validation, audio discovery, recording-specific GPU proof, graceful Stop, failure/cancellation, contained processes, output collision/no-replace safety, and owned-cleanup tests. Generated FFmpeg tests exercise video/audio recording and full decoding without capturing a physical desktop or microphone.

Split-specific coverage checks the recording-only surface, absence of conversion navigation/services, ignored dropped video files, unchanged recording defaults, minimum-window rendering, deferred output-folder creation, shared progress parsing, bounded independent pipe readers, and asynchronous recording-folder selection.

Portable tests require a current ThinLTO recorder.exe. They stage Recorder.exe and documentation into exclusively owned temporary output, verify bytes and manifest identity, and check that FFmpeg is not bundled. They must not leave extra releases in persistent dist output.

Recorder 0.1.88 passed its standalone deployable build and final complete suite: 188 passed, zero failed, ignored, measured, filtered out, or warnings. Generated video/audio recording, full decoding, recording GPU probes, output safety, and independently named temporary portable packaging passed using the trusted FFmpeg supplied at this project root. Final source changes after the build were test-only; no production code changed. HISTORY.md records the detailed outcome and corrections. Historical Converter outcomes remain provenance rather than substitutes for this standalone verification.

## Optional physical and native review

The inherited recording workflows were previously accepted as part of Converter on Andreas's tested setup. The new standalone Recorder's native appearance, relocated launch, physical capture/audio routing, playback/synchronization, and performance have not yet been independently confirmed in this split.

For a concise native check, launch Recorder, verify its recording-only controls and FFmpeg discovery, make a short moving-area recording with the intended audio input, stop and review playback/sound/duration, and confirm that an existing recording is not overwritten. Check window recording and the resize-stop acknowledgement when using that mode.

Other GPUs, mixed-DPI monitor arrangements, compositor/occlusion behavior, unavailable devices, and arbitrary FFmpeg/player combinations are not universally established by generated tests. These are evidence boundaries, not permission to install drivers, bypass security, or silently substitute capture targets or audio inputs.