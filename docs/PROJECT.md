# Recorder

## Purpose and features

Recorder is a compact Windows application for recording a full monitor, a selected area, or one application window. It provides audio-input selection, automatic or manual frame rate, mouse-pointer control, validated GPU encoding with CPU selection before capture when unavailable, elapsed time, diagnostics, and safe MP4 output.

This is an independent recording-only fork of Converter. It has no video-file conversion, dropped-file processing, conversion queue, batch/watchfolder, codec/quality sliders, Repair, stabilization, deinterlacing, or multichannel conversion-audio policy. Converter's project is outside this work and must remain untouched.

## Application and capture

Cargo package and executable identity are recorder/Recorder. The application opens directly on recording controls; there are no Convert/Record tabs. Initial and minimum window size remain 600x640 logical pixels, with scrolling for the controls. The inherited embedded icon remains until a replacement is explicitly requested.

Full screen records one selected monitor. Area mode uses an explicitly requested local static preview and maps the selected rectangle to physical pixels. Preview pixels are neither saved nor transmitted. Window mode binds a concrete handle and process/thread identity, not a title search or unrestricted program tracking. Capture target changes retain the existing validation and graceful-stop behavior. Completed saved recordings stopped by resizing retain the acknowledgement popup.

## Recording profiles and audio

Recording settings and validated resources are immutable for an admitted request. Auto FPS uses the relevant monitor's known refresh rate; unknown refresh requires an explicit manual choice rather than a silent substitute. Manual choices are 24, 25, 30, 50, 60, and 120 FPS. Capture and output use the same snapshotted FPS.

The CPU profile remains H.264 libx264 fast/CRF 23. Recording GPU profiles remain independent, validated against the selected FFmpeg and FPS using generated frames: NVIDIA p4/CQ 20, AMD low-latency/speed CQP 20, Intel veryfast/global-quality 20. Automatic priority remains NVIDIA, AMD, Intel, then CPU. Failed live recording never silently restarts on another encoder; a failed backend remains excluded until recheck.

Default recording device means the Windows capture endpoint, not computer playback audio. Offer only validated advertised DirectShow inputs plus No sound. Selected audio is mandatory, uses its literal validated identity, and records AAC 128 kb/s at 48 kHz. Playback-loopback and combined microphone/playback capture are not implemented or advertised.

## Output and lifecycle safety

An explicit output folder must already be an accessible absolute directory. Without one, prepare Recordings beside the running Recorder executable only after an admitted Record attempt, never during initialization, rendering, or Browse/cancel. Reuse that directory without touching existing contents; a file occupying the name is an error.

Names are Recording-[WindowName-]YYYY-MM-DD-HHMMSS.mp4, with suffixes for collisions. Only exclusively reserved .recorder-* temporary MP4 files may receive overwrite permission. Safe finalization requires successful encoder exit, closed process/pipes, valid basic MP4 structure, flushing, and a no-replace move. A container check does not prove full playback quality.

Stop requests graceful FFmpeg finalization. Unresponsive processes retain the existing termination deadline and owned incomplete-output cleanup. Window-target changes may preserve a safely finalized partial recording with an explicit stop reason. Existing recordings, unrelated files, and other projects' resources must not be removed as cleanup.

## External FFmpeg

FFmpeg remains external. Release discovery first checks beside Recorder, independently of the working directory, without arbitrary PATH/current-directory search. Debug builds additionally try the Recorder project root. Browse validates a session-only external choice; Recheck rediscovers standard locations.

The inherited Download feature is explicit and user-triggered. It retains fixed approved FFmpeg-Builds HTTPS locations, Windows certificate validation, publisher checksum, bounded archive/extraction checks, candidate validation, replacement/rollback, installed revalidation, bounded sharing-conflict retries, and owned cleanup. Recorder uses its own user-agent and .recorder-ffmpeg-download-* staging namespace. Never automatically download prerequisites, install drivers, disable security controls, or delete old recovery folders.

Executable validation allows 60 seconds per relevant process; recording GPU probes retain their existing eight-second process budgets. Native process creation, driver, and filesystem calls are not promises of interruptible hard wall-clock deadlines. Download remains gated during active recording, pending admission, and relevant discovery.

## Architecture

- src/app.rs and src/record_ui.rs: recording-only application, controls, admission, local area selection, and background service polling.
- src/capture.rs and src/capture_windows.rs: target metadata, physical geometry, identity checks, and requested previews.
- src/recording.rs, src/recording_names.rs, and src/recording_resize_notice.rs: immutable recording requests, lifecycle, names, and resize acknowledgement.
- src/audio.rs, src/audio_windows.rs, and src/audio_service.rs: bounded DirectShow inventory, default endpoint resolution, and scoped discovery.
- src/gpu.rs and src/recording_gpu.rs: adapter/encoder proof and independent recording profiles.
- src/media.rs: recording progress/time parsing, temporary-name recognition, destination checks, and unchanged even-canvas padding.
- src/recording_streams.rs: independent bounded progress/diagnostic pipe readers, preserving 4096-byte lines and 16-KiB/64-line diagnostic retention.
- src/folder_picker.rs: asynchronous recording-output selection without batch scanning.
- src/ffmpeg.rs, src/ffmpeg_compat.rs, and src/ffmpeg_download.rs: executable validation, command compatibility, and explicit installation.
- src/output.rs, src/platform.rs, src/process.rs, and src/probe_progress.rs: safe files, contained processes, bounded probes, and generic telemetry.
- src/portable.rs: independently named portable packaging and confined packaging smoke tests.

Conversion-only modules, tests, retired NNEDI source, and the conversion encoding reference are removed from this fork. Retained dependencies support the recording UI, Windows capture/audio, safe FFmpeg download, and embedded icons; no new framework or shared cross-project crate is introduced.

## Build, packaging, and tests

Keep .minigit/project.toml and ownership bound to Recorder. Use the shared MiniGit workflow and existing native Cargo backend. Cargo.lock must be retained. Check during development; build a ThinLTO application before the final Windows full suite because its portable smoke requires the current thin-release/recorder.exe under Cargo's effective target directory.

Explicit --prepare-portable stages Recorder.exe, README.md, ACCEPTANCE.md, and MANIFEST.txt into a fresh dist/Recorder-v<version> folder. FFmpeg is never bundled or installed by packaging. Normal builds/tests must not create extra persistent release packages. The packaging smoke uses RECORDER_PORTABLE_TEST_OUTPUT, confined to an exclusively owned recorder-package-* fixture directly under the canonical system temporary directory; close handles/processes and surface cleanup failures.

Recorder 0.1.88 passed its standalone deployable build without errors/warnings. The final complete suite passed 188 tests, zero failed, ignored, measured, filtered out, or warnings. No production code changed after the successful build; the final changes were test-only FFmpeg-header coverage and use of the normal bounded executable validation in a generated-recording smoke. The user supplied the trusted project-root ffmpeg.exe required by the media tests. Actual generated video/audio recording, full decoding, GPU readiness, safe outputs, and temporary portable packaging passed without capturing a physical desktop or microphone. Native standalone playback, physical device routing, performance, mixed-DPI geometry, and relocation remain unreported evidence boundaries, not additional mandatory completion gates. Documentation-only updates require no unchanged rebuild or suite repetition.

## Working records

docs/README.md is concise usage guidance. docs/ACCEPTANCE.md distinguishes automated evidence from physical/native review. docs/HISTORY.md retains append-only chronological outcomes, including inherited Converter history as provenance rather than current Recorder scope. docs/BACKLOG.md owns task context and the single Session handoff.

The user may directly complete/remove backlog tasks. Respect the supplied current structure and monotonic counters, do not recreate removed historical tasks, and do not infer a persistence defect from their absence. Use normal supported backlog operations. Save a handoff only for genuinely unfinished work; clear it after completed work is verified and recorded.