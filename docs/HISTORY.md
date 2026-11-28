# Converter History

Chronological implementation outcomes and validation.

## 2026-11-06: T01 Establish the Windows application architecture, compact two-tab shell, and build/test baseline

### Outcome

Established the Rust desktop foundation and compact Convert/Record interface. Media operations are explicitly disabled until their implementation tasks are completed; the interface does not claim that conversion, recording, FFmpeg discovery, or GPU detection already works.

### Changes

- Selected eframe/egui 0.31.1 with the Glow renderer on the existing Cargo scaffold.
- Added an 800x600 initial window with a 640x480 minimum and scrollable tab contents.
- Separated the native entry point, application interface, and independent settings into main.rs, app.rs, lib.rs, and settings.rs.
- Added the agreed conversion and recording controls, default values, and honest preview/status text.
- Added headless rendering tests, settings/default tests, and window-size checks.
- Updated PROJECT.md with the implementation architecture and remaining technical decisions.

### Validation

- Windows Cargo Check succeeded in 54.46 seconds.
- MiniGit reported 10 tests passed, 0 failed, 0 ignored, and 0 warnings.
- The subsequent Windows Debug compilation passed with 0 errors and 0 warnings.
- The Debug compilation reported no test results captured; it is compilation evidence only. Test evidence comes from the separate successful Test run.
- No interactive desktop, capture, audio, GPU, or media-playback validation has been performed.

### Remaining work

- Continue with T02 through T08.
- Run the consolidated interactive Windows validation under T08 after the approved implementation range.
- Retain the Cargo.lock generated during dependency resolution for reproducible application builds.

## 2026-11-06: T02 Integrate external FFmpeg discovery, Browse selection, availability status, and safe process execution

### Outcome

Implemented background FFmpeg discovery, executable validation, manual selection, and responsive status reporting. Conversion and recording remain disabled pending their implementation tasks.

### Changes

- Search beside the running executable first; Debug builds additionally try the compile-time project root.
- Do not search arbitrary working-directory or PATH locations.
- Validate candidates using an explicit executable path and a -version argument, requiring a successful exit and an FFmpeg version banner.
- Add native Browse selection, Recheck, the selected executable path/version, red missing status, and bounded error details.
- Keep probing and file selection off the UI thread. Cancelling Browse restores the preceding selection/state.
- Add a short-probe process runner with closed stdin, independently drained stdout/stderr, bounded diagnostic retention, and timeout cleanup.
- Add tests for discovery precedence, development fallback, spaces in paths, invalid banners, missing candidates, nonblocking service transitions, cancellation, subprocess arguments, failure diagnostics, and timeouts.
- Correct a native-envelope parsing collision by using a shorthand Rust path field in the test fixture instead of a standalone path initializer.

### Validation

- MiniGit reported the corrected patch applied and compilation passed with 0 errors and 0 warnings.
- The separate Test run passed all 29 tests with 0 failures and 0 warnings.
- Fresh authoritative extracts verified the inserted application structure and corrected FFmpeg fixture after the parsing failure.
- Discovery tests use controlled validators; subprocess tests use the Rust test executable. These are not proof that the user's particular FFmpeg binary or native Browse dialog has been exercised interactively.

### Remaining work

- Under T08, verify startup discovery against the supplied root-level FFmpeg, manual Browse, cancellation, and missing/invalid executable feedback on Windows.
- Manual FFmpeg selection is session-only. Persistent settings remain an explicit design decision.
- The bounded process runner is for short probes. Long-running conversion and recording need their own progress, cancellation, shutdown, and output-finalization lifecycle.

## 2026-11-06: T03.1 Conversion jobs, naming, resolution limits, and CPU/audio profiles; T03.2 Safe output groundwork

### Outcome

Completed and automatically validated the conversion-planning portion of T03.1. Implemented and validated the temporary-output and finalization groundwork for T03.2. The background conversion worker and GUI queue integration remain unfinished; T03 is not complete.

### Changes

- Added src/conversion.rs with supported-video filtering, exclusion of generated files, settings snapshots, preserved filename stems, existing-output checks, CPU/audio argument construction, resolution filters, and progress/duration parsing.
- CPU conversion arguments use libx264 slow/CRF 23, optional Opus 64 kb/s audio, and MP4 faststart.
- Added orientation-aware shrink-only resolution bounds and even-canvas padding for odd dimensions; these defaults still need consolidated visual review.
- Added src/output.rs with exclusive temporary sibling reservation, normal cleanup of unfinished output, basic top-level MP4 structure checks, flushing, and Windows no-replace finalization.
- Added windows-sys 0.59.0 with Foundation and Storage_FileSystem features.
- Corrected a missing fn keyword in a new planning test before the successful validation runs.

### Validation

- Conversion-planning Check passed with 0 errors and 0 warnings; the separate Test run passed all 51 tests.
- Output-safety Check passed with 0 errors and 0 warnings; the latest separate Test run passed all 65 tests with 0 failures and 0 warnings.
- Output-safety tests exercised temporary cleanup, truncated/invalid container rejection, and preservation of a destination created after temporary reservation.
- MP4 test fixtures contain synthetic top-level boxes, not playable video. No actual conversion, playback, capture, audio-device, or GPU validation is claimed.
- The next large background-worker patch was reported as not dispatched because older terminal responses were pending.
- Fresh Cargo.toml and src/lib.rs extracts still show the pre-worker dependencies and modules: no JobObjects features and no jobs/platform module declarations. The blocked worker payload is not part of the verified implementation.

### Remaining work

- Finish T03.2 by implementing the sequential worker, progress and diagnostic readers, cancellation/shutdown, process containment, and safe finalization.
- Do not reuse the blocked payload blindly: its test fixture includes a standalone Rust path initializer that can collide with the native-envelope path grammar. Use shorthand fields or the exact MiniGit-supplied boundary if requested.
- Implement T03.3 GUI drag-and-drop, queue/status display, progress, and Cancel integration.
- Continue the already approved T04 through T08 afterward.
- Keep unavoidable user/physical-device tests grouped at the end of the approved range.

## 2026-11-06: T03.2 Sequential conversion worker; T03.3 Drag-and-drop queue integration

### Outcome

Completed T03.2 and implemented T03.3. CPU conversion is connected to drag-and-drop, progress, distinct file statuses, cancellation, and bounded clearable history. T03.3 and parent T03 remain open for consolidated native interaction and visual acceptance, recorded in T03.3 To test.

### Changes

- Added src/jobs.rs with a single active encoder, bounded queue/history, per-input settings and executable snapshots, independent bounded pipe readers, duration/progress tracking, cancellation of active/waiting work, and orderly shutdown.
- Added src/platform.rs with anonymous kill-on-close Windows jobs. Children start suspended, are assigned before resumption, and fail closed on containment errors. Descendants are terminated before waiting for pipe EOF.
- Completion requires a successful encoder exit, pipe cleanup, a cancellation check, valid basic MP4 structure, flushing, and no-replace finalization. progress=end alone cannot complete a job.
- Added responsive Convert-tab admission, truthful CPU status, progress below 100 percent until finalization, expandable diagnostics, Cancel, and Clear finished.
- Corrected a payload parsing collision using shorthand fixture fields and a transport-corrupted generic declaration using spaced generic syntax.
- A PATCH-PATCH follow-up unexpectedly selected a thin-release build instead of tests and bumped Cargo package version to 0.1.1; the undeclared profile failed before compilation. Subsequent explicit compile_test actions ran the intended tests.
- After one sequencing fixture timed out during a later test run, tightened thread resumption to require a prior suspend count of one. Zero-count instrumented threads no longer count as a successful initial-thread resume.

### Validation

- Worker checkpoint: 84 passed, 0 failed, 0 ignored, 0 warnings.
- Latest combined checkpoint: 90 passed, 0 failed, 0 ignored, 0 warnings.
- Controlled fixtures cover sequencing, duplicate inputs, failure after progress=end, invalid output despite successful exit, output races, oversized diagnostics/progress, cancellation, shutdown, snapshot semantics, history clearing, and process-tree cleanup.
- Headless tests cover both compact tabs, all status rows, unavailable FFmpeg, Record-tab drop rejection, pathless drops, and oversized batches.
- The supplied root-level ffmpeg.exe passed an actual generated-media smoke test: CPU conversions with sound and No sound, full video/audio decoding of the results, required audio retention for the sound profile, absent audio for No sound, original-byte preservation, and temporary cleanup.
- Actual smoke media is short 160x120 synthetic content. This does not prove native drag-and-drop interactions, general playback compatibility, portrait/odd-dimension appearance, GPU behavior, recording, or physical-device behavior.

### Remaining work

- Resolve T03.3 native and visual acceptance during the consolidated test round.
- Continue independent T04 folder processing, then T05-T08.

## 2026-11-06: T04.1 Bounded folder enumeration; T04.2 Explicit-start folder queue integration

### Outcome

Completed T04.1 and implemented T04.2. Folder selection is asynchronous and does not start work. Start snapshots the selection, recursion policy, settings, and executable; candidates enter the existing conversion queue with backpressure. T04.2 and parent T04 remain open for their consolidated native acceptance protocol.

### Changes

- Added src/folders.rs with cooperative cancellation, a 16-candidate channel, depth-first enumeration bounded to 64 directory levels and 1,000,000 entries, and at most eight bounded diagnostic messages.
- Reused the conversion planner to exclude unsupported, generated/internal, and already-converted inputs. Nested symbolic links and Windows reparse entries are excluded; canonical candidates must remain within the selected root.
- Connected background folder selection, explicit Start, scan counters/errors, bounded admission batches, and shared Cancel. A full conversion queue applies backpressure instead of discarding discovered files.
- Documented that cancellation cannot interrupt an already-blocked OS filesystem call; dropping a scanner does not block the GUI waiting for such a call.
- Exposed a test-only command factory to verify admission and snapshot behavior without executing arbitrary media or launching a shell.

### Validation

- Latest complete Test run: 104 passed, 0 failed, 0 ignored, 0 warnings.
- Scanner tests cover flat/recursive filtering, missing roots, occupied destinations, cancellation with a full channel, entry/depth limits, bounded diagnostics, reparse-attribute policy, and picker completion/cancellation state.
- GUI/service integration tests cover selection without starting, required Start prerequisites, shared cancellation, and a deliberately full 256-job queue followed by admission of all 40 additional folder inputs exactly once.
- The backpressure test verifies settings and executable snapshots despite subsequent UI-setting changes. Its command factory deliberately fails before starting an encoder; actual media conversion/decode evidence remains the separate supplied-FFmpeg smoke test.
- Native folder dialogs, real junction behavior, physical interaction, and visual acceptance remain in T04.2 To test.
- Reporting the observed PATCH-PATCH test-to-build substitution to MiniGit was refused twice by its unowned cross-project routing gate, including an explicit user-requested retry. No MiniGit Bug Report was created. Do not repeat unchanged reporting attempts without an ownership/routing change.

### Remaining work

- Resolve the grouped T03.3/T04.2 native acceptance protocols later.
- Continue independent T05 GPU discovery/profiles and T06-T08.

## 2026-11-06: T05.1 GPU validation; T05.2 Backend integration and fallback; T05.3 Recovered NVIDIA reference

### Outcome

Completed implementation and automated verification of T05.1, T05.2, and T05.3. Parent T05 remains open for grouped native/physical acceptance. NVIDIA reference recovery is resolved; no missing-reference decision remains.

### Changes
- Added src/gpu.rs with session adapter inventory, exact FFmpeg encoder-list parsing, backend-specific arguments, and actual bounded encode probes requiring successful exit, at least one encoded frame, and terminal progress.
- Added src/gpu_service.rs with one asynchronous probe worker, executable-scoped results, stale-result rejection, explicit recheck, and truthful unavailable/inconclusive CPU status.
- Recovered the user-supplied Packafilm_GPU1080 reference. Integrated NVIDIA p7/QP 30 and the designated encoder controls, removed Blu-ray compatibility, retained MP4 faststart, and kept application-controlled shrink-only software scaling. Alternate QP 36 and CPU scripts do not replace the approved profiles.
- Added independent AMD CQP 23/balanced and Intel global-quality 23/medium profiles. Preference is NVIDIA, then AMD, then Intel, considering only encoders that passed their full-profile probe.
- Added src/encoding.rs and per-job/folder-Start backend snapshots. GPU startup, actual frame progress, completed output, and CPU fallback report only the selected/actual backend.
- A failed GPU attempt may retry CPU once using a new exclusively reserved temporary. Cancellation and occupied destinations do not trigger retries. A bounded GPU failure cause survives successful or failed CPU fallback.
- Extended Windows process-job containment to short probes as well as media workers, so process exit closes their kill-on-close jobs. Descendants are stopped before pipe-EOF collection.
- Preserved the reference and interpretation in docs/ENCODING_REFERENCE.md; the batch scripts were read as data, not executed.

### Validation
- GPU capability/service checkpoint: 117 passed, 0 failed, 0 ignored, 0 warnings.
- Latest integrated checkpoint: 126 passed, 0 failed, 0 ignored, 0 warnings.
- Tests cover exact encoder matching, failed/truncated probes, actual-frame evidence, deterministic preference, vendor-specific options, recovered NVIDIA settings, stale/mismatched executable identities, CPU override, audio/filter/output argument preservation, and inconclusive detection.
- Controlled encoder fixtures cover GPU success, fresh-temporary CPU retry, preserved failure causes, disabled GPU, cancellation without retry, occupied-destination protection, and failure of both attempts.
- Actual supplied-FFmpeg capability probes ran. Their test accepts explicit usable/unavailable outcomes and does not assert that this machine has any particular working GPU. Existing actual CPU conversion/decode smoke coverage still passes.
- Authoritative reads verified the profile, argument builder, per-job fields, fallback control flow, and shared probe containment changes.

### Remaining work
- T05 To test owns actual device outcomes, NVIDIA quality/speed comparison, AMD/Intel hardware acceptance where available, real media playback, and truthful status through real driver failures.
- Continue independent T06 recording and T07-T08.

## 2026-11-06: T06.1 Capture targets and local area preview; T06.2 Recording lifecycle; T06.3 Record-tab integration

### Outcome

Completed T06.1-T06.3 implementation and automated verification. Parent T06 remains open for native/physical acceptance. The current recording path supports No sound with libx264 fast/CRF 23; T07 still owns audio-device routing and separately validated GPU recording profiles.

### Changes

- Added src/capture.rs and src/capture_windows.rs with bounded background monitor/window inventory, physical-pixel geometry, session refresh-rate metadata, concrete window identities, and target-change validation.
- Full screen means the selected monitor. Area selection uses an explicitly requested local snapshot, bounded to 960x600 preview pixels, with normalized drag coordinates mapped back to physical monitor coordinates. Preview pixels are not written to files or transmitted.
- Window requests use a concrete hwnd input, never title matching or a desktop substitute. Minimized/cloaked/closed targets are rejected; identity, dimensions, and automatic-rate monitor/refresh changes stop recording safely.
- Added src/recording_names.rs with local timestamps, bounded Unicode-safe window-name sanitization, and stable naming. Recording-only reserve_unique/finalize_unique methods preserve existing or racing timestamp destinations using atomic no-replace moves; conversion collision behavior remains unchanged.
- Added src/recording.rs with contained process ownership, shared bounded progress/diagnostic readers, graceful q/EOF Stop, stop-timeout cleanup, elapsed time, target monitoring, and safe successful-exit/MP4 finalization.
- Added src/record_ui.rs with monitor/window selection, local area selection, asynchronous output-folder Browse, Record/Stop/elapsed/status, stale-target rejection, and a snapshotted request constructor.
- Automatic frame rate uses the selected target's discovered refresh rate and fails explicitly if unknown; manual rates remain explicit. Conversion/folder work and recording are deliberately non-concurrent in the first version.
- Corrected an unavailable primary-monitor constant re-export and one fixture-helper type mismatch before successful verification.

### Validation

- Capture geometry/preview checkpoint: 132 passed, 0 failed, 0 ignored, 0 warnings.
- Recording naming/finalization checkpoint: 138 passed, 0 failed, 0 ignored, 0 warnings.
- Recording worker checkpoint: 150 passed, 0 failed, 0 ignored, 0 warnings.
- Latest integrated checkpoint: 159 passed, 0 failed, 0 ignored, 0 warnings.
- Tests cover negative monitor origins, reversed/clamped rectangle drags, size/coordinate bounds, pointer/FPS arguments, concrete-window input, identity/resize/rate changes, thumbnail sizing, Unicode/path sanitization, timestamp validation, and recording-name races.
- Controlled processes cover graceful Stop, elapsed freezing, failure after progress=end, invalid MP4 despite successful exit, forced timeout cleanup, target-change stopping, shutdown, and oversized diagnostics.
- An actual supplied-FFmpeg generated-video recording used the real recording output profile, graceful Stop, finalization, and full decoding. Its input was explicitly replaced with lavfi test video; no desktop/window/microphone capture occurred.
- Headless GUI tests use synthetic preview pixels and controlled target inventories. They cover area-dialog rendering, stale-monitor/window rejection, non-concurrent admission, supported request prerequisites, and automatic/manual-rate snapshots.
- Authoritative reads verified recording lifecycle, unique output handling, and native preview resource cleanup.

### Remaining work

- T06 To test owns real monitor/DPI/area/window behavior, compositor limitations, hwnd compatibility, pointer visibility, physical playback, and application-close acceptance.
- Continue T07 audio routing and GPU recording profiles, then T08 packaging/documentation and grouped acceptance.

## 2026-11-07: T07.1 Audio discovery groundwork and session 1 checkpoint

### Outcome

Prepared a coherent, buildable checkpoint for the user's explicit request to continue in a new session. T07.1 remains open and partially implemented. Useful unblocked T07/T08 work remains; this is a continuation handoff, not completion or an all-work-blocked stop.

### Changes
- Added src/audio.rs with bounded DirectShow device-list parsing, explicit source identities/plans, FFmpeg device-token quoting, and unique mapping from a Windows default capture endpoint GUID to an advertised alternative identity.
- Added src/audio_windows.rs with metadata-only eCapture/eConsole default endpoint lookup and COM/allocation cleanup.
- Pinned windows 0.59.0 with Media Audio and COM features alongside windows-sys 0.59.0. Cargo resolved the additional packages successfully.
- Kept ambiguous/unavailable defaults explicit rather than substituting a microphone, playback endpoint, or first enumerated input.
- Added T07.1 Verification context with the precise partial state and next steps.

### Validation
- Latest new-code validation: Cargo Check succeeded in 19.32 seconds with no reported errors or warnings.
- Latest full suite remains the earlier 159 passed, 0 failed, 0 ignored, 0 warnings checkpoint, before the new audio modules were added.
- The new audio parser/default mapping has not yet received unit tests, live endpoint validation, or UI integration. Cargo Check did not execute device discovery or record audio.
- Existing generated-media evidence covers CPU conversion and No sound recording with graceful Stop and decoding; it is not physical microphone, playback, desktop, or window acceptance.

### Remaining work
- Continue T07.1 with parser/default-mapping/quoting tests and a single-worker, executable-scoped asynchronous audio discovery service.
- Complete T07.2 independent recording GPU validation and T07.3 resolved audio/profile UI snapshots and generated audio/video validation.
- Continue T08 portable packaging, setup/limitations documentation, and automated checks.
- Keep T03.3, T04.2, T05, and T06 parked only for their existing grouped native/physical acceptance protocols. Do not repeat their completed implementation work.

## 2026-11-07: T07.1 Audio discovery; T07.2 Recording GPU profiles; T07.3 Audio/profile integration; T08.1 Portable release; T08.2 Usage and acceptance guidance

### Outcome

Completed the remaining T07 implementation and prepared an actual Converter 0.1.3 ThinLTO portable folder without bundling FFmpeg. Implemented T08 portable safety checks and human-facing setup/usage/evidence guidance. Parent acceptance tasks remain open for the consolidated native/physical session; this is not physical-device or subjective-quality acceptance.

### Changes

- Added controlled DirectShow/default-endpoint/quoting tests and one executable-scoped asynchronous audio inventory worker. Rechecks and executable changes discard obsolete results without overlapping workers or retry loops. Ambiguous friendly-name fallbacks and duplicate alternative identities fail closed.
- Added independent recording GPU profiles and executable/FPS-scoped generated-frame probes. Conversion proof is not recording proof. Integrated CPU-before-capture fallback, snapshotted GPU proof, truthful statuses, and failed-live-backend exclusion across FPS changes and GPU toggles until explicit recheck.
- Integrated advertised input selection, unique Windows default capture resolution, mandatory selected-audio mapping, AAC 128 kb/s at 48 kHz, No sound, and resolved Record-time audio/settings/profile snapshots. A failed live recording never restarts automatically on CPU.
- Added release-only --prepare-portable staging with exclusive versioned directories, collision suffixes, byte-for-byte copy verification, a bounded sizes/build-identity manifest, and owned-file-only failure cleanup. No FFmpeg binary is copied, installed, downloaded, replaced, or executed by packaging.
- Retained the generated Cargo.lock by correcting .gitignore; generated dist output is excluded. Added the native thin-release Cargo profile and a fat-LTO release profile. Added README usage/setup/limitations and ACCEPTANCE evidence boundaries and grouped protocols.

### Validation

- Audio inventory/service checkpoint: 175 passed, 0 failed, 0 ignored, 0 warnings.
- Independent recording-profile checkpoint: 183 passed, 0 failed, 0 ignored, 0 warnings.
- Integrated recording audio/GPU checkpoint: 190 passed, 0 failed, 0 ignored, 0 warnings.
- Portable fixture/document checkpoint: 198 passed, 0 failed, 0 ignored, 0 warnings.
- Final complete Windows suite: 199 passed, 0 failed, 0 ignored, 0 warnings. Actual supplied-FFmpeg generated video/sine audio used the recording pipeline, graceful Stop, output finalization, and mandatory full video/audio decoding. No physical desktop/window/microphone/playback capture occurred.
- The first deployable build exposed MiniGit's native --profile thin-release route instead of the attempted project command override. Added that profile, removed misleading overrides, and successfully built version 0.1.3 with zero errors or warnings. The failed earlier attempt had advanced the version to 0.1.2; the successful attempt advanced it to 0.1.3.
- The new release smoke initially failed because it assumed a project-local target directory. Corrected it to derive Cargo's effective shared target from the running test executable; the final 199-test result includes successful actual release-only preparation.
- Authoritative manifest verification confirms dist/Converter-v0.1.3: x86_64-windows; Converter.exe 5,638,230 bytes; README.md 10,192 bytes; ACCEPTANCE.md 5,964 bytes; no bundled FFmpeg. The smoke checked copied bytes, manifest version, and exactly four package files. It never launched the GUI.
- Narrow authoritative reads verified structural changes, profile wiring, resolved recording argument/admission contracts, failure exclusion, package mode, and the resulting manifest. No additional tests are needed for the subsequent documentation/task-state checkpoint.

### Remaining work

- T03.3/T03: native drag/drop/status/cancel, playback, portrait bounds, and odd-dimension visual acceptance.
- T04.2/T04: native folder dialog, recursive/exclusion/junction behavior, counters, and cancellation acceptance.
- T05: actual conversion GPU availability, vendor quality/performance, and truthful real-device fallback.
- T06/T07: physical monitor/area/window/DPI/compositor/pointer behavior, hwnd compatibility, real capture/default/input/disconnect behavior, synchronization, recording quality/frame rate, and native failure handling.
- T08: GUI startup from a relocated portable folder, external FFmpeg discovery on the intended machine, and the grouped native workflows above. Do not bundle FFmpeg or install prerequisites without separate approval.

## 2026-11-07: T09 linked controls, native feedback, and transactional drag correction

### Outcome

Implemented a corrective linked-slider interaction following Andreas's reports of inconsistent displayed positions, missing hard-lock behavior, and stuck/snap-back dragging. Current Cargo package version is 0.1.12. The final correction compiles and passes the complete 271-test checkpoint. Native confirmation of the final interaction remains outstanding; T09.2 and parent T09 remain open.

### Changes

- Conversion controls expose integer quality positions and native speed steps: CPU five, NVIDIA seven, AMD three, Intel seven. GPU captions identify QP, CQP, or Global quality rather than claiming CRF equivalence.
- Replaced the initial donor-priority-only behavior with lock handling. The first hard-lock correction preserved the latest other control across updates but could retain an older lock across separate drags, leaving movement blocked.
- Added UI-owned ManualAdjustment transactions. Each gesture captures its origin and lock once; all previews are recalculated from that origin. A different previously adjusted control remains fixed for the gesture. A new drag of the already-latest control releases the older protection.
- Movement is restricted to reachable discrete positions. A locked control is never used for spillover. Returning along a held drag does not accumulate redistribution drift.
- Replaced sequential temporary-value slider painting with input collection, accepted-state resolution, and then painting of all three handles and native captions from the same accepted model. Reachable rail segments and Locked/Limited indicators explain constraints.
- Added held-limit, release, re-grab, same-frame painted-state, native-speed-caption, gesture-reversal, untouched-gesture, and exhaustive bounded-state re-grab regressions. Interaction state is separate from queued settings snapshots.

### Validation

- Earlier integrated checkpoint: 259 tests passed with no failures, ignored tests, or warnings.
- First hard-lock checkpoint initially had 263 passes and one failing new test: it incorrectly expected selecting an already-displayed Fast preset to count as a new adjustment. Correcting that test yielded 264 passes with no failures, ignored tests, or warnings. This did not establish native usability; subsequent user feedback exposed stuck/snap-back interaction.
- Final transactional correction: compile action reported zero errors and zero warnings, but captured no test results. A separate explicit test action then reported 271 passed, zero failed, zero ignored, zero measured, zero filtered out, and zero warnings.
- The final suite includes tests inspecting painted handle positions and native captions against accepted settings, including the press frame and held/release frames. It also checks re-grabbing the latest control across all bounded tick states and supported positions.
- Patch preparation required correction of two missing expected_hashes fields. A PATCH-PATCH replace-block correction was refused as unsupported; single-line anchors successfully inserted the missing guards. That follow-up compiled rather than providing test evidence, so the explicit standalone test action was necessary.
- This checkpoint does not confirm native pointer behavior, visual readability, physical GPU compatibility, subjective quality/performance, or physical recording/device acceptance. No current 0.1.12 portable package was established by the reported build/test result.

### Remaining work

- First native continuation: reproduce the reported T09.2 sequence in the newly built executable, confirm its title-bar version, hold at a limit, release without a handle jump, re-grab the latest slider, reverse direction, and switch sliders while checking the captured lock and consistent captions.
- Keep T09.2 and parent T09 open until that native interaction and the existing compact-window/GPU/conversion acceptance protocol are resolved.
- Existing T03.3/T04.2/T05/T06/T07/T08 native, physical-device, relocated-portable, playback, and quality protocols remain outstanding.
- This wrap-up changes documentation only; do not rerun the successful suite or rebuild solely for these records.

## 2026-11-07: T09 linked-slider balance; T09.1 monotonic redistribution; T09.2 framed controls and startup validation

### Outcome

Replaced the superseded conserved-budget/hard-lock interaction with a quality/speed-derived relative-size model. Andreas confirmed the corrected balance worked before requesting further presentation and startup changes. Those subsequent changes and the requested defaults pass the complete automated suite and a separate deployable build. T09.2 and T09 remain open for final native acceptance.

### Changes

- Relative size is derived from actual discrete encoder choices: Small-file travel = 60 - ceil((Q + S)/2), with normalized quality and speed in 0-60. Best/slowest and worst/fastest produce the midpoint; best/fastest gives Big file and worst/slowest gives Small file. This is a preference model, not a byte-size prediction.
- Quality and speed changes preserve the other encoder choice. Size dragging follows one monotonic discrete path from the gesture origin, with soft manual-history preferences rather than locks. Removed blue reachability bars and Locked/Limited labels.
- Conversion GPU recognition now runs per selected verified FFmpeg executable, not per slider setting. Startup has a spinner; slider changes preserve inventory and backend choice. Different FFmpeg selection starts a new check. Explicit profile-scoped probe APIs and separate recording validation remain intact. Baseline startup availability does not guarantee every configuration; existing job failure/fallback handling remains.
- Added equal-sized frames, exact requested labels, thin neutral rails with symmetric ticks and light circular handles, and no hover help or quality/preset/Relative only captions. Removed the snapshot explanation and FFmpeg path indicator. FOUND is green; NOT FOUND is red; pending validation shows CHECKING.
- Startup conversion quality is 28, the nearest integer to the quality midpoint, and speed is the slowest native preset. Initial derived size is 46/60 toward Small file. Recording settings remain separate and unchanged.
- GUI alternatives were discussed only. No framework migration was authorized or implemented.

### Validation

- Latest complete suite: 264 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out, 0 warnings.
- Regression coverage includes balance corners, the reported best-quality/slowest-speed midpoint, same-frame painting, matching frame geometry and labels, discrete settings, monotonic held size sweeps, reversal, snapshots/history, and startup inventory stability across slider changes.
- The default-value checkpoint initially failed one reversal assertion because a moved-and-returned gesture correctly retained manual history while a direct no-op did not. Corrected the assertion to compare encoder values separately and explicitly verify manual history; the complete suite then passed.
- Subsequent separate deployable build: 0 errors and 0 warnings. The build response contained no test results; the preceding explicit test action owns test evidence. Last test log reported package 0.1.17; the final build response did not expose its possibly bumped version.
- No current portable artifact/version, exhaustive GPU capability matrix, physical capture, or final subjective appearance acceptance was established. Documentation updates do not require repeating the successful suite or build.

### Remaining work

Native-test the fresh project executable for defaults, mockup styling, equal frames, FFmpeg status colors, first-drag stability, startup-only GPU checks, and representative safe conversion/fallback. Preserve the existing T03.3/T04.2/T05/T06/T07/T08 acceptance protocols without redoing completed implementation.

## 2026-11-07: T05 NVIDIA CUDA Lanczos; T09.2 live encoder captions and quality through 40

### Outcome

Implemented the requested NVIDIA CUDA Lanczos resizing and restored live quality/preset captions. Conversion quality now reaches 40. Both changes passed source-region verification, compile checks, a separate deployable build, and the complete 270-test suite. T05, T09.2, and T09 remain open for their required native acceptance.

### Changes

- NVIDIA 720p/1080p uses the existing orientation-aware, aspect-preserving, shrink-only dimensions with scale_cuda and interp_algo=lanczos. Software decoding and explicit NV12 upload precede CUDA resizing; download preserves the existing software even-canvas padding before NVENC encoding. No change remains padding-only. This is not the reference script's fully GPU-resident pipeline.
- Startup and explicit profile probes exercise the same CUDA resizing path on generated 1080p frames resized to 720p. CPU fallback retains its independent software filter. AMD, Intel, recording, no-overwrite finalization, cancellation, audio, and faststart remain unchanged.
- Shared quality bounds are integer 20-40. Gestures, normalization, endpoint painting, argument tests, and startup inventory tests cover the extended range. Quality 28 and slowest-speed startup defaults remain unchanged; their derived initial relative size is now 42/60.
- Current backend-specific quality is painted beneath Worst but small, such as QP40 for NVIDIA; the current native preset is beneath Fast but big, such as p7. Captions and handles use the same accepted model after input resolution. Shared measurements and equal caption-row reservations preserve matching frames without shrinking fonts.
- User confirmed the earlier comparison output was freshly converted after deleting its predecessor, ruling out the proposed existing-output explanation. The precise cause of the script-versus-Converter size difference remains unproven; this implementation does not promise identical output size.

### Validation

- Incremental compile checks passed with zero errors and zero warnings. Narrow authoritative rereads verified inserted filter, probe, caption, and test regions.
- Separate deployable build passed with zero errors and zero warnings. Its response contained no test results.
- Subsequent explicit complete suite: 270 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out, 0 warnings.
- Regression coverage includes QP40/p7 reaching NVIDIA arguments, CUDA filter bounds/padding, no-resample No change, independent software CPU fallback, all quality values through 40, backend-specific captions, same-frame painted values, extended-range monotonic gestures, and startup GPU inventory stability.
- Passing automated tests does not establish actual NVIDIA availability, native CUDA compatibility, subjective image quality, identical file sizes, or physical recording acceptance. No exact deployed version is inferred from the build response.

### Remaining work

Native-test the fresh project executable: check current quality/preset captions beneath the lower labels, QP40 reachability, unchanged quality-28 startup, matching frames and readable text, stable gestures, startup-only GPU checks, and disposable NVIDIA 1080p conversion with playable output and truthful backend/fallback status. Compare with the script only using the same original and intentionally matched QP/preset/dimensions; do not assume equal file sizes. Keep all previously pending parent-task physical/native protocols.

## 2026-11-07: T04.2 framed batch controls; T09.2 conversion layout and headline styling

### Outcome

Implemented the requested resolution-row, drop-headline, folder-frame, and START-button presentation. Source verification, compile check, separate deployable build, and the complete 270-test suite passed. Native appearance and existing task acceptance remain pending.

### Changes

- Output resolution (downscale only) now shares a horizontal row with its dropdown on the right. Removed the separate Only shrink; preserve picture proportions row; actual downscale-only/aspect-preserving behavior is unchanged.
- The centered window-wide drop headline is dark orange, RGB 255/140/0.
- Folder Browse, selected-path display, Include subfolders, START, and scan status are grouped inside a frame. Batch convert is centered beneath the frame. Pick folder appears immediately left of Browse, and the selected path wraps on its own row.
- Removed the old folder-exclusion explanation from the visible controls without changing generated-input exclusion or existing-output skipping.
- START uses dark-red fill RGB 139/0/0, white text, and the same 72x26 minimum size as the GPU buttons. Folder/FFmpeg readiness, picker-busy and scan-active gates, explicit-start behavior, snapshots, cancellation, and conversion safety remain unchanged.
- Andreas ended the script-versus-Converter file-size investigation, noting that a different script/settings may have been used. Its unproven cause is not an outstanding implementation blocker, and no further comparison protocol is requested.

### Validation

- Compile check passed with 0 errors and 0 warnings. Narrow authoritative rereads verified the headline, layout, batch frame, START styling, and updated test regions.
- A separate deployable build passed with 0 errors and 0 warnings; its response did not contain test results.
- Subsequent explicit complete suite: 270 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out, 0 warnings.
- Extended headless regressions cover initial/minimum window sizes, headline centering/color, the resolution dropdown to the right, Pick folder preceding Browse, Batch convert below START, retained subfolder/path controls, removed explanation text, and absence of unintended folder/job startup.
- Automated rendering does not establish final subjective color/layout acceptance or native folder-dialog behavior. No exact executable version is inferred.

### Remaining work

Review the fresh executable for the requested inline resolution controls, orange drop headline, framed folder controls with centered Batch convert caption underneath, and dark-red white-text START matching GPU-button sizing. Confirm readable wrapping at initial/minimum sizes and unchanged native folder selection/explicit-start behavior. Preserve previous CUDA/slider and unrelated parent-task native acceptance; do not resume the abandoned file-size investigation unless requested.

## 2026-11-07: T04.2 batch corrections; T09.2 compact controls; T10, T10.1, T10.2 codec selection

### Outcome

Implemented and built the compact UI corrections and H.264/HEVC/AV1 selection with codec-specific GPU validation and same-codec CPU fallback. The final complete suite passed 287 tests with no failures, ignored tests, or warnings. T10.1 and T10.2 are complete; parent T10 and existing native-acceptance tasks remain open.

### Changes

- Shortened titles to Quality, Speed, and Size while retaining established frame widths and 160-pixel input rails. Reduced spare caption/row spacing without reducing fonts. Reserved scrollbar space and right-column clearance; tightened and left-aligned the resolution controls.
- Moved Batch convert inside the folder frame above Pick folder / Browse. START is centered and text-sized, with bright red fill and white text even while unavailable; readiness and actual click gates remain intact.
- Added Output format beneath resolution, default H.264 with HEVC/AV1 alternatives in MP4. CPU implementations are libx264/libx265/libaom-av1; AV1 CPU uses native cpu-used steps 0/2/4/6/8, CRF, and zero target bitrate. HEVC receives hvc1 tagging. Missing encoders fail rather than being installed or silently replaced.
- Preserved H.264 reference-derived GPU behavior and added separate HEVC/AV1 native profiles. Capability checks require the exact requested codec encoder and a successful generated-frame probe, not H.264 availability or a listing alone.
- Scoped asynchronous discovery and admission proof to executable plus codec, with revision/worker identity rejection, one active worker, and no slider-triggered rediscovery. Dropdown changes update the selected codec before slider rendering so native captions agree in the same frame.
- Preserved immutable queued/folder snapshots, codec-preserving GPU-to-CPU retry with fresh temporaries, CUDA Lanczos NVIDIA resizing, independent CPU filtering, audio, cancellation, originals, and no-overwrite finalization. Recording remains independent.
- Removed the genuinely hardcoded libx264 CPU activity label; it now reports generic Using CPU. Andreas withdrew the apparent AV1/HEVC running-job discrepancy as a likely settings change. No further hardware or old file-size investigation is requested.

### Validation

- Compact-layout checkpoint: 271 tests passed with zero failures, ignored tests, or warnings.
- Production compile checks and deployable builds passed with zero errors/warnings. The latest package/build checkpoint is 0.1.24.
- Initial 287-test attempts passed 286 and failed only the headless sequential format-dropdown interaction. An initially dispatched test correction had not reached the file, confirmed by an authoritative reread. The delivered correction settled initial/open-popup layout; a final test-only correction settled the closed HEVC popup before locating the next dropdown. Actual H.264-to-HEVC-to-AV1 pointer selection and same-frame AV1 CPU caption assertions were retained.
- Final complete suite: 287 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out, 0 warnings. The test-only harness fixes followed the production build; production code was unchanged after that build.
- New coverage includes codec encoder/profile arguments, exact-codec listing and failed-probe refusal, executable/codec stale-result races, no slider-triggered checks, native preset captions, codec gesture identity, queued snapshots, and controlled HEVC/AV1 GPU-failure-to-CPU completion with fresh temporary cleanup and untouched originals.
- The final corrected test region was authoritatively reread. Existing actual supplied-FFmpeg H.264/generated-recording smoke tests passed. Controlled HEVC/AV1 fixtures and bounded GPU probe outcomes do not establish new-codec playback or physical hardware compatibility.

### Remaining work

Follow T10 To test for native available-machine codec validation, actual output-codec/playback checks, and truthful same-codec fallback. Follow T09.2 To test for final compact appearance, labels, START ready/unavailable behavior, wrapping, and stable interactions. Keep all other existing parent-task native/physical protocols. Exact GPU model and current selected FFmpeg version were not established; do not infer hardware AV1 capability or resume the withdrawn discrepancy investigation without a new request.

## 2026-11-07: T09.2 tab-first navigation and Convert-only drop section

### Outcome

Moved Convert / Record to the top with a divider underneath. The drop headline now occupies a separate Convert-only section and disappears on Record. Native visual acceptance remains pending.

### Changes
- Preserved centered orange headline styling and shared FFmpeg status on both tabs.
- Hid the conversion drop warning on Record along with the headline.
- Left file-drop handling, queued settings, recording, and conversion safety unchanged.
- Extended the initial/minimum-size regression to check Convert-to-Record-to-Convert visibility, tab ordering, divider placement, headline centering, and color.

### Validation
- Compile check and separate deployable build passed with zero errors and warnings.
- Initial suite passed 286 tests and failed only the extended rendering test after a tab change. The test now settles cached top-panel clipping geometry before inspecting paint output; all visibility and layout assertions remain.
- Final complete suite passed 287 tests, zero failed, ignored, measured, filtered out, or warnings. Test log identifies package 0.1.25.
- Authoritative rereads verified the production layout and test-only settling correction. No production code changed after the successful deployable build.

### Remaining work

Review the fresh executable: tabs should be above the divider; Convert should show the separate drop section, Record should not, and switching back should restore it. Preserve all other existing native acceptance protocols.

## 2026-11-07: T09, T09.2 accepted; compact-width and text-brightness refinement

### Outcome

Andreas accepted the presentation and authorized closing T09.2 and parent T09. The state operation succeeded. Requested follow-up refinements preserve readable slider widths, compact the right-hand options, allow a 600x480 minimum window, and brighten ordinary text.

### Changes

- Replaced equal half-window allocation with font-measured slider space and a compact right column. Slider frames retain their established unwrapped width instead of compressing when the application narrows.
- Made Output format selected-text-sized with a nearby arrow. Aligned the batch frame to the actual resolution-dropdown right edge.
- Reduced minimum width from 640 to 600 logical pixels; minimum height remains 480 and initial size remains 800x600.
- Matched ordinary text to enabled No sound checkbox text. Preserved explicit semantic colors.
- Painted unavailable conversion GPU labels at normal text brightness while preserving disabled interaction and validated-availability gates.
- Kept settings-before-slider rendering, snapshotted conversion behavior, media safety, and recording behavior unchanged.

### Validation

- Initial multi-operation layout delivery rolled back without committing source changes because its intermediate wrapper edit failed the balance guard. A clean corrected envelope applied and passed compilation without warnings.
- Source rereads verified the layout, measured dropdown, style, GPU-label, minimum-size, and regression-test changes.
- An initial full suite passed 286 tests and failed the new batch/dropdown edge assertion. The production correction sizes the batch frame from the actual dropdown response rather than the assumed column width; the alignment assertion remains.
- Corrected deployable build passed with zero errors/warnings. Final complete suite passed 287 tests with zero failed, ignored, measured, filtered-out tests, or warnings.
- Passing checks include unwrapped slider labels, stable slider positions at both window sizes, aligned right edges, text-color matching, unavailable GPU-label brightness, and rejection of unavailable choices.

### Remaining work

T09/T09.2 remain closed by user acceptance. Review the subsequent width/brightness refinements through ordinary native feedback; other tasks retain their own outstanding conversion, codec/playback, recording, hardware, and portable-launch acceptance.

## 2026-11-07: T08 Converter executable and native-window icon integration

### Outcome

Connected the MiniGit-generated icon assets to Converter's Windows build and native viewport. The deployable build succeeded, and the final complete suite passed 289 tests. Native icon appearance and MiniGit's expected central integration remain unverified.

### Changes
- Added build.rs and pinned winresource 0.1.31 to compile assets/icon.ico as a Windows executable resource, with asset-change rebuild tracking.
- Added native_options in src/main.rs to assign the compile-time-included assets/icon.png to the window while preserving initial/minimum dimensions.
- Kept the bounded portable-preparation branch before GUI setup; no loose runtime icon files are required.
- Added binary tests for decoded PNG/native viewport configuration and ICO directory/data bounds.
- Andreas questioned why this required project-specific wiring and expected MiniGit to handle it centrally. No MiniGit source inspection or central fix has occurred.

### Validation
- Authoritative rereads verified Cargo metadata, build.rs, native setup, and both new tests.
- Compile check and separate deployable build passed with zero errors/warnings.
- First suite attempt passed 286 library tests and timed out in the existing controlled four-attempt GPU fallback test before binary tests ran. The helper has a ten-second deadline; no icon assertion failed.
- An unchanged complete rerun passed 289 tests, zero failed, ignored, measured, filtered out, or warnings. No timeout, conversion implementation, or assertion was weakened. The preceding log identified package 0.1.29.
- Tests validate source asset structure and viewport assignment; they do not inspect the final executable's PE resources or establish Windows shell-cache/native appearance acceptance.

### Remaining work

Check the icon visually after launching the newly built executable. Resolve Andreas's preference for MiniGit-owned integration before making further structural changes; distinguish asset generation, executable embedding, window-icon configuration, and shell caching. Preserve all unrelated pending native acceptance.

## 2026-11-08: T03, T03.3, T04, T04.2, T05, T10 native acceptance; T09, T09.2 window sizing, Log, and framed controls

### Outcome

Andreas accepted drag-and-drop conversion, folder conversion, codec selection, and GPU conversion. Closed T03, T04, T05, and T10 with their subtrees, and cleared completed To test protocols for T03.3, T04.2, T05, and T10. T09/T09.2 remain closed by earlier acceptance. Implemented the requested window-size, Log, and control-presentation refinements.

### Changes

- Set both default and minimum window dimensions to 600x640 logical pixels and updated regression assertions. The window can still be enlarged; the intermediate default-only change was superseded by Andreas's clarification.
- Renamed Files to Log and Clear finished to Clear log without changing terminal-history-only clearing.
- Disabled horizontal auto-shrinking for the Log viewport so its vertical scrollbar stays at the right edge, including with short filenames.
- Replaced blue tab selection with transparent rounded frames. Increased tab padding/minimum height for the requested two-pixel width/height growth.
- Active conversion/folder work and recording display separate one-pixel red outlines extending one pixel outside the relevant tab frame, independently of selected tab. The initial red-fill version was superseded by Andreas's clarified outline-only request.
- Applied transparent rounded frames and frame-only selection to GPU/CPU controls; reduced their minimum size from 72x26 to 64x24.
- Preserved vendor colors, readable unavailable labels, disabled availability gates, backend preferences, codec proof, media safety, and existing icon wiring.

### Validation

- Final deployable build passed with zero errors and warnings.
- Complete suite passed 290 tests, zero failed, ignored, measured, filtered out, or warnings.
- Authoritative rereads verified tab activity wiring, frame painting and tests, backend controls and tests, Log labels, and full-width scrolling.
- Added a navigation activity regression and extended backend/rendering regressions for transparent fills, outline geometry, compact dimensions, frame-only selection, and a thirty-row short-filename Log viewport.
- Native workflow acceptance is Andreas's explicit report; it does not establish independently witnessed tests of unavailable GPU brands or every possible encoding combination.

### Remaining work

T06/T07 native recording acceptance and T08 portable-release acceptance remain. Fresh native feedback on the latest cosmetic refinements and icon appearance is welcome. The question of MiniGit-owned icon integration remains uninvestigated; no MiniGit fix or automatic removal of Converter's icon wiring is authorized.

## 2026-11-08: T07 correct literal DirectShow audio device identities

### Outcome

Corrected an audio argument-construction bug exposed by Andreas's failed area-recording attempt. The screenshot showed FFmpeg failing to find the selected audio-only device; it did not establish an area-selection failure. Implementation and automated validation passed; native recording retest remains pending.

### Changes
- Removed added shell-style single quotes and quote escaping from AudioPlan::ffmpeg_input. The advertised identity is now passed unchanged after audio= in one argument.
- Preserved valid spaces, actual quote characters, backslashes, and equals signs in identities.
- Rejected colon-containing identities explicitly because the DirectShow parser treats colon as a device separator. Retained empty, control-character, and 4096-byte bounds checks.
- Confirmed RecordingRequest validation uses this helper before recording, and recording_arguments pushes its result directly into the argument vector.
- Replaced the old test that asserted the incorrect quoted string with moniker, literal-name, argv-preservation, and invalid-separator regressions. Tests never execute the command or open an input.
- Updated T07 To test with the specific native area/audio retry and preserved outstanding audio, GPU, FPS, and synchronization acceptance.

### Validation
- Deployable build passed with zero errors and warnings.
- Complete suite passed 290 tests, zero failed, ignored, measured, filtered out, or warnings.
- Authoritative rereads verified the corrected helper and regression test.
- Inspected FFmpeg's DirectShow parse_device_name implementation: its device-name parsing does not remove the added quotes. This is consistent with the reported failure; the exact selected FFmpeg version and all physical-device behavior remain unverified.

### Remaining work

Restart the newly built Converter and retry the same area with the intended audio input, then Stop and verify playable video and requested sound. Recheck recording GPU first if a previous failure excluded that backend. T07 and T06 remain open until their physical/native protocols are accepted; retain new diagnostics if recording still fails. No automatic device substitution, microphone capture during tests, or prerequisite installation was introduced.

## 2026-11-08: T06, T07 pin recording output frame rate and validate generated-media timing

### Outcome

The native follow-up log confirmed the intended audio input opened after the identity correction, but playback appeared frozen. The log showed 120 FPS input, 1000000 FPS output, and 9833 duplicated frames. Added explicit recording output FPS from the immutable capture snapshot. Implementation and generated-media validation passed; native motion, duration, and synchronization remain pending.

### Changes

- Added one output -r using request.fps after all input arguments, shared by CPU and GPU recording profiles.
- Kept area geometry, padding, selected audio, AAC settings, Stop/finalization, backend proof, and no-restart behavior unchanged.
- Extended argument tests for 24/25/30/50/60/120 FPS, matching input/output rates, a single output-rate option, and ordering after the last input.
- Extended the supplied-FFmpeg generated recording smoke to a bounded 120 FPS source with a one-microsecond timebase. The test stops normally, fully decodes output, checks frame/duration bounds, and checks decoded frames against 120 FPS timing.
- Updated T07 To test for a 5-10 second moving-area recording with sound, realistic playback duration, and fresh diagnostics if failure persists.

### Validation

- Production deployable build passed with zero errors and warnings.
- Initial test compilation caught the new test assigning a u32 FPS into the existing Fixed(u16) enum. Corrected this test-only conversion with a checked conversion; no production code changed after the build.
- Final complete suite passed 290 tests, zero failed, ignored, measured, filtered out, or warnings.
- Authoritative rereads verified the output-rate placement and generated-media/argument tests.
- Automated media uses generated frames rather than physical capture. Native input opening is evidenced by Andreas's log; audible playback, physical frame delivery, and synchronization are not yet accepted.

### Remaining work

Restart the newly built Converter, record a moving test window or clock in the chosen area for 5-10 seconds with the intended sound, Stop, and compare motion/playback duration with the actual recording. Preserve new input/output FPS and final frame/dup/drop diagnostics if it fails. Keep T06/T07 open; do not substitute another device, silently omit sound, or change unrelated accepted conversion workflows.

## 2026-11-08: T06 lazy default recording folder; T07 updated-FFmpeg compatibility and native follow-up

### Outcome

Implemented Andreas's requested Recordings default beside the running executable, created only when recording starts without an explicit folder. Corrected a recording input-option incompatibility exposed by the newer FFmpeg. The final deployable build passed and all 293 tests passed without warnings. Native default-folder confirmation and the separate NVIDIA availability investigation remain pending.

### Changes

- Allowed unspecified output folders during request preparation and lexical admission without creating directories.
- Added background folder preparation after target validation/cancellation checks. The default uses the running Converter executable's parent, not the working directory.
- Created only the default child when needed; reused existing directories and retained their contents. Explicit chosen folders bypass default resolution/creation and are not recreated if missing.
- Rejected relative explicit paths, a file occupying Recordings, and access/creation failures without overwriting data or silently choosing another destination.
- Updated the Record UI to explain the deferred default, while keeping the explicit setting None until the user chooses a folder.
- Removed explicit thread_queue_size overrides from production recording inputs after the new FFmpeg rejected them as input options. Updated generated-media input replacement and added an assertion preventing these overrides from returning.

### Validation

- Final production build passed with zero errors and warnings.
- New folder fixtures passed in the first suite attempt. That attempt failed a generated recording smoke because the retained input queue option was incompatible with the new FFmpeg.
- Corrected the production command as well as the fixture, without weakening media/timing assertions.
- Final complete suite passed 293 tests, zero failed, ignored, measured, filtered out, or warnings.
- Authoritative rereads verified lazy preparation, admission/UI behavior, fixture coverage, input arguments, and regression assertions.
- Folder tests use fixture executable paths, not the real test executable's directory. Generated media does not capture a desktop or microphone.

### Native evidence and remaining work

Andreas reported area recording working, fullscreen at 30 FPS with No sound working, and later 120 FPS working after GPU recheck, before changing FFmpeg. This does not prove which component caused the earlier high-rate failure or establish audio synchronization.

The previous FFmpeg rejected handle-based Firefox window input. Andreas subsequently supplied a build identified as 2026-11-05-git-0893feba65, then reported NVIDIA unavailable for both conversion and recording, including H.264. The actual NVIDIA/NVENC probe failure has not been captured; do not assume a driver/API/profile cause or change drivers. Window capture with the new executable is not yet confirmed.

T06/T07 remain open, with native protocols updated. Next appropriate checks are the lazy default folder and the actual NVIDIA validation failure. T08 portable release and the unresolved MiniGit-owned icon-integration question remain separate. Prior accepted conversion/control task states are unchanged.

## 2026-11-08: T11 explicit FFmpeg download and revalidation; T05 NVIDIA conversion compatibility and probe routing

### Outcome

Implemented the requested Download button and safe adjacent FFmpeg installation. Andreas confirmed download/install/revalidation, then confirmed working NVIDIA conversion after the H.264 probe-routing correction. The final deployable build and complete 308-test suite passed without errors or warnings.

### Changes

- Added explicit Windows x86_64 GPL latest-release download between Browse and Recheck, using the requested FFmpeg-Builds asset and publisher checksum. Media remains local; downloads never run automatically.
- Added bounded HTTPS transfer, fixed-host redirects, streamed integrity checking, bounded ZIP validation/extraction, x86_64 PE checks, pre/post-install executable validation, exclusive adjacent staging, retained previous-executable backup, and recovery material on uncertain installation outcomes.
- Kept work asynchronous and gated replacement during active media/probe work. Installation success refreshes executable-scoped GPU/audio discovery; failure clears executable proof and requires explicit revalidation.
- Replaced removed NVIDIA -vsync options with -fps_mode passthrough in H.264/HEVC/AV1 conversion and updated argument regressions. No automatic legacy-option fallback was introduced.
- Extended executable validation to 60 seconds and codec-aware conversion probes to 30 seconds. Added exact per-brand conversion diagnostics and explicit GPU recheck.
- Removed the H.264-only legacy probe shortcut so normal GUI discovery reaches the same codec-aware path as HEVC and AV1. Explicit profile probing and independent recording profiles remain separate.

### Validation

- The initial standalone log established an NVENC API mismatch with driver 596.72. After Andreas updated to 621.14, basic NVIDIA encoding succeeded. The full conversion-profile/CUDA command subsequently also encoded three frames with exit code 0.
- Native Download initially reached executable validation but timed out under the old short budget. A later suite failed five supplied-FFmpeg preconditions because project-root ffmpeg.exe was absent; the cause of that disappearance was not established. No assertions were weakened or skipped.
- Andreas restored FFmpeg using Download and confirmed successful installation/revalidation. The installed build identified itself as N-128560-g967f0ffb10-20261107.
- Converter's own diagnostics then exposed a remaining NVIDIA timeout with the H.264 legacy dispatch. Corrected that dispatch; Andreas reported that NVIDIA conversion now works.
- Final full suite: 308 passed, zero failed, ignored, measured, filtered out, or warnings. Source rereads verified the corrected installer structure, failure-proof invalidation, GUI diagnostics/recheck, and GPU dispatch.
- New offline tests cover checksums/redirect confinement, bounded/interrupted transfer, selective extraction, backups, unsafe ZIP members, invalid payloads, prevalidation/final-recheck failures, rollback, locked destinations, and service refresh/failure handling. These tests do not perform network downloads or physical capture.

### Remaining work

T11 implementation and native user acceptance are complete. T06/T07 physical recording/audio acceptance, the lazy default recording-folder native check, and T08 portable relocation remain separate pending protocols. NVIDIA recording and unavailable vendor hardware are not accepted by the successful conversion result. The unresolved MiniGit-owned icon-integration question remains separate.

## 2026-11-08: T12 legacy FFmpeg timestamp compatibility; T13 temporary portable smoke output

### Outcome

Implemented advertised-capability selection between modern fps_mode and legacy vsync, applied consistently to probes and actual conversions. Corrected the portable smoke so automated tests no longer retain project dist packages. Production build passed without errors/warnings; the final complete suite passed 321 tests without failures or warnings. T12 in-application old/new verification remains pending; T13 automated output isolation and cleanup are verified.

### Changes

- Added a bounded -h long query during executable validation, preferring advertised fps_mode support and otherwise using advertised vsync support. No inference from version dates and no generic encoding-failure retry decide the mode.
- Stored VideoSyncMode in VerifiedFfmpeg. Both common GPU probing and the actual queued conversion factory use the shared snapshot-aware command constructor; only passthrough timing pairs are normalized.
- Added selectable-mode diagnostics and offline parser, normalization, probe-command, conversion-command, CPU-preservation, and snapshot-identity regression coverage.
- Scoped the portable smoke's output override to its child process and an existing ordinary namespaced fixture immediately below the canonical system temporary directory. Default explicit release output remains project-root dist.
- Retained real built-executable invocation, byte comparisons, manifest/version checks, external-FFmpeg checks, and no-GUI/no-capture behavior. The fixture guard cleans output, and the smoke asserts successful cleanup.
- Gave only the controlled four-subprocess fallback-chain test a 40-second total wait. Production deadlines and all behavioral/output-safety assertions remain unchanged.

### Validation

- Andreas's 2021 build N-102851-gb62c602551-ga61d190972+2 rejected fps_mode, then passed the complete NVIDIA/CUDA probe with legacy vsync: three frames and exit code 0.
- Compatibility implementation passed the 319-test checkpoint. After adding portable-output coverage, one full suite timed out in the controlled four-attempt GPU fallback fixture while starting Intel; the portable smoke and its new isolation tests passed.
- After the test-only wait correction, the complete suite passed 321 tests: zero failed, ignored, measured, filtered out, or warnings. Authoritative rereads verified production command wiring, diagnostics, temporary-output confinement/cleanup, and the corrected wait with unchanged assertions.
- No existing dist releases or FFmpeg backup/recovery folders were deleted. No MiniGit edits were sent; a read-only MiniGit project-document request timed out, and Andreas moved shared policy work to another session.

### Remaining work

T12 needs final in-application selection/conversion review with old and modern FFmpeg copies. Broader old-codec/filter/hardware compatibility is not established by the timestamp fix. T06/T07/T08 retain their independent native protocols. FFmpeg backup retention remains intentional; the contents of the specifically queried .converter-ffmpeg-download-43380-0 folder were not supplied and must not be guessed.

## 2026-11-08: T14, T14.1, T14.2, T14.3 FFmpeg sharing-conflict retries, successful-install cleanup, and active-version display

### Outcome

Implemented all three T14 code outcomes and passed the deployable build and complete 329-test suite without errors or warnings. T14 and its children remain open pending the targeted in-application review. This entry supersedes permanent successful-install backup retention; failed-install recovery remains protected.

### Changes

- Resolve T14 from the current backlog and create T14.1/T14.2/T14.3 through MiniGit backlog operations before implementation.
- Retry only raw Windows sharing error 32, preserving io::Error until the reporting boundary. Each commit/rollback permits twenty 100 ms retry pauses; other errors return immediately. No unrelated process termination or security changes.
- Remove only the current attempt's archive, successful-replacement backup, and empty owned staging directory after installed validation. Preserve failed commit/recheck recovery, older folders, and unexpected contents. Report cleanup failures explicitly and require Recheck rather than restoring stale proof.
- Display the idle verified FFmpeg version identifier beside FFmpeg; suppress stale versions during checking/downloading. Update the Download tooltip and usage/project guidance.

### Validation

- Three incremental compile checks and a separate deployable build passed with zero errors/warnings.
- Complete suite: 329 passed, zero failed, ignored, measured, filtered out, or warnings.
- New controlled regressions cover retry exhaustion/raw codes, early success, non-retry errors, actual released/persistent Windows file locks using an injected no-sleep wait, successful cleanup, unrelated/older-folder preservation, induced cleanup failure, retained rollback material, and current/stale version text.
- Authoritative rereads verified retry wiring, cleanup-after-validation integration, added regressions, and active-heading integration. No release download, desktop/microphone capture, driver change, or MiniGit edit was introduced by this work. Existing recovery folders and dist releases were not cleaned up.

### Remaining work

Run the newly built Converter through Recheck followed by Download once discovery is idle. Confirm successful installation/revalidation, the displayed active version, removal of that successful attempt's staging folder, and preservation of pre-existing recovery folders. If sharing conflicts persist, retain the complete error and recovery path; the lock holder is not established. Native UI/download acceptance remains pending, and T12/T06/T07/T08 keep their independent protocols.

## 2026-11-08: T14, T14.3 Compact FFmpeg status and Remove sound presentation

### Outcome

Applied Andreas's follow-up presentation choices. The final deployable build passed without errors/warnings; the complete suite passed 330 tests with zero failed, ignored, measured, filtered out, or warnings. T14 remains open for final presentation review, not further implementation.

### Changes

- Restore plain FFmpeg in the header. The full verified version remains in Conversion GPU diagnostics; no shortened version or creation-date header remains.
- Show download progress only while the operation is active. Hide the persistent installed/rechecked sentence after completion.
- Classify missing executable access using std::io::ErrorKind::NotFound. All-missing discovery retains NOT FOUND and unavailable proof without a redundant path/error paragraph. Keep permission, invalid-executable, mixed-candidate, download, installation, and recovery failures visible.
- Rename only the conversion checkbox from No sound to Remove sound; preserve its settings binding and audio behavior. Recording's No sound choice remains unchanged.
- Update PROJECT.md and README.md to describe the final behavior.

### Validation

- The production follow-up builds passed with zero errors/warnings.
- Final full suite: 330 passed, zero failed, ignored, measured, filtered out, or warnings.
- Remove the two obsolete version-heading tests and add three regressions for typed absence classification, quiet NOT FOUND, and retained non-absence failures.
- Authoritative source rereads verified the literal heading, active-only status gate, existing diagnostics/error rendering, conversion checkbox binding, absence classification wiring, and new tests.
- Andreas supplied a screenshot showing FOUND and the install/recheck/temporary-files-removed message before the final presentation changes. This establishes reported native workflow success, not an independent filesystem inspection of every older recovery folder.
- No additional network download, physical capture, driver/security change, MiniGit edit, or cleanup of pre-existing recovery/dist folders was introduced.

### Remaining work

Review the newly built compact header, retained Conversion GPU diagnostics, absence of the idle success sentence, and Remove sound caption. No repeated Download, forced missing-file setup, or deliberate lock creation is required solely for this visual check. T12/T06/T07/T08 keep their separate acceptance protocols.

## 2026-11-08: T06, T06.4, T07, T08, T12, T14, T14.1, T14.2, T14.3 Native acceptance and resize-stop acknowledgement

### Outcome

Andreas reported all four consolidated review groups checked OK: compact presentation, portable relocation/discovery, old/new FFmpeg compatibility, and recording/audio workflows. Completed To test protocols were cleared and T06, T07, T08, T12, and T14 were marked complete through backlog operations.

The additional T06.4 resize-stop popup is implemented and complete. Its deployable build passed without errors/warnings, and the full suite passed 334 tests with zero failed, ignored, measured, filtered out, or warnings.

### Changes

- Add an application-level modal with the exact message Recording stopped due to window resizing and an OK button, independent of the selected tab.
- Observe completed resize stops with saved output once per recording. Acknowledging the same completion does not reopen the notice; later recordings can notify again.
- Share WINDOW_RESIZED_STOP_REASON between capture validation, notification gating, and the controlled worker regression while preserving the existing capture-validation wording.
- Keep manual Stop, cancellation, other target changes, failed/incomplete recordings, absent output, encoder behavior, finalization, and existing error handling unchanged.
- Update project, usage, and acceptance guidance to distinguish reported native acceptance, automated popup evidence, and environment-specific limitations.

### Validation

- User acceptance applies to the four published review groups on the tested setup; it is not independent verification of every GPU, monitor topology, device-disconnect case, FFmpeg build, or compositor edge condition.
- Deployable build: zero errors/warnings. Full suite: 334 passed, zero failed, ignored, measured, filtered out, or warnings.
- Four new headless tests cover cause/phase/output gating, repeated observation after acknowledgement, later recordings/name reuse after an active recording, exact message, and an actual simulated OK click.
- The existing controlled recording-worker test verifies the canonical resize reason, saved output, and temporary cleanup.
- Authoritative rereads verified the new module, application-level observation/rendering hook, shared capture constant, and worker regression.
- No desktop/window/microphone capture was performed by automation. The new popup's native appearance was not separately observed. No network installation, driver/security change, MiniGit edit, or cleanup of pre-existing releases/recovery folders was introduced.

### Remaining work

T15 Repair remains queued and unimplemented. No implementation is currently in flight.

## 2026-11-08: T16, T16.1, T16.2 Session-only watchfolder discovery and current-setting admission

### Outcome

Implemented and built opt-in watchfolder monitoring. T16.1 and T16.2 are complete; parent T16 remains open only for its grouped native To test protocol. The deployable build passed without errors/warnings, and the corrected final complete suite passed 348 tests with zero failed, ignored, measured, filtered out, or warnings.

### Changes

- Add a checkbox before Pick folder and the requested explanation modal, with a left red/white Yes start converting button and Cancel. Neither selection nor opening/cancelling confirmation starts monitoring.
- Add bounded background polling using the existing folder planner/exclusions. Require unchanged size/modification time over at least two seconds, omit empty files, retain sixteen candidates with backpressure, and stop explicitly at 10,000 tracked paths or incomplete/error-bearing scans.
- Snapshot current settings, verified executable, and backend candidates at each queue admission. Preserve existing queued snapshots, original/output protections, and no automatic repeated attempts for an unchanged failed input.
- Stop discovery on uncheck, Cancel, folder/scope changes, exit, or discovery/queue failure. Uncheck preserves queued media work; shared Cancel also cancels it. Gate recording and FFmpeg replacement while monitoring.
- Keep all new filesystem fixtures beneath atomically reserved temporary roots, wait for owned workers before cleanup, and surface cleanup failures.

### Validation

- Initial complete suite: 345 passed and one obsolete batch-alignment assertion failed because Pick folder now follows the requested checkbox. No watchfolder behavior test failed.
- Correct the layout regression to verify the unchanged batch-frame edge and the new leading checkbox rather than the old label position. Final full suite: 348 passed, zero failures/warnings, including binary tests.
- Controlled tests cover full-queue retention, later-admission codec/resolution/audio/executable snapshots, unchanged-failure suppression, existing/new/nested-file discovery, output exclusions, tracking limits, full-channel cancellation, actual Yes/Cancel clicks, recording admission, and owned cleanup.
- Authoritative rereads verified production wiring, controller/scanner code, fixture tests, and the corrected alignment assertion. No network download or physical capture was performed for these tests; packaging smoke output stayed in its owned temporary fixture.

### Remaining work

T16 native interaction/playback review is parked in its To test context. Polling/settling is heuristic and does not prove a slow writer has closed its file. T17 and T19 remain eligible P1 work; T15 and T18 remain P2 work.

## 2026-11-08: T17, T19 Processing unit dropdown and enlarged resize acknowledgement

### Outcome

Implemented both P1 presentation changes. The deployable build and complete 350-test suite passed with zero errors, failures, ignored, measured, filtered-out tests, or warnings. T17 and T19 retain only their compatible native To test protocols; T15 and T18 remain eligible independent work.

### Changes

- Replace the conversion GPU/CPU button group with Processing unit immediately beneath Output format. Preserve validated NVIDIA/AMD/Intel/CPU startup priority, explicit preferences, codec/executable proof, fallback candidates, immutable queued snapshots, and recording isolation.
- Offer only validated GPU options and CPU. Pending discovery shows Checking rather than claiming an old GPU is usable; CPU remains selectable. Apply explicit selections to slider captions in the same frame.
- Use theme-native CPU text and retain available-vendor colors. Update folder-admission guidance to refer to Processing unit instead of obsolete backend buttons.
- Give the resize-stop modal a 420-pixel content width, 90-pixel minimum content height, additional spacing, and centered OK. Keep its exact message, cause/output gates, acknowledgement behavior, and application-level hook.

### Validation

- Compile check and deployable build passed without errors/warnings. Complete suite: 350 passed, zero failed, ignored, measured, filtered out, or warnings.
- Headless regressions perform actual dropdown opens and CPU/GPU selections, check unavailable-choice omission and pending CPU selection, preserve all inventory-priority/preference/snapshot assertions, and verify minimum-window row order.
- Existing resize-notice tests now additionally verify enlarged frame dimensions and OK centering within two pixels before their actual simulated dismissal and no-reopening checks.
- Authoritative rereads verified model/controller integration, removal of the old button row, dropdown tests, modal geometry, and the updated tests. The final follow-up changes only obsolete user-facing wording; no behavioral test was repeated for that text.
- No physical capture, driver/security change, network installation, MiniGit modification, or cleanup of existing releases/recovery folders was performed.

### Remaining work

Grouped native review remains in T16/T17/T19 To test. Continue T15 Repair, then T18 header placement; neither depends on those reviews.

## 2026-11-08: T15, T15.1, T15.2, T15.3, T15.4, T15.5 Optional Repair controls and verified filter composition

### Outcome

Implemented all five technical children and marked them complete through backlog operations. Parent T15 retains only grouped native restoration-quality/performance review. The production deployable build passed without errors/warnings. After correcting two test assumptions, the complete suite passed 364 tests with zero failed, ignored, measured, filtered out, or warnings.

### Changes

- Add four compact optional checkbox rows below Batch convert, initially off. Deflicker uses a 2-30-frame window/default 10; weak Deblock uses fixed 8-pixel blocks and strength 1-10/default 3; hqdn3d Denoise uses strength 1-6/default 2; Deshake offers 16/32/48/64-pixel search ranges/default 16.
- Store typed Copy/Clone repair settings inside ConversionSettings. Existing dropped-file, folder-Start, watchfolder-admission, and queue snapshots carry them without references to later UI edits.
- Compose software yuv420p repair in Deflicker/Deblock/Denoise/Deshake order before the existing CPU/CUDA shrink-only resize and even-canvas padding. All-disabled chains are byte-for-byte unchanged. Every codec/backend retains enabled filters; same-codec CPU fallback cannot silently remove them.
- Validate enabled bounds and retain original diagnostic text plus enabled filter names on failed conversions. Keep audio, codec controls, recording isolation, cancellation, original protection, temporary ownership, and no-replace finalization unchanged.
- Add exclusively owned, atomically reserved generated-media fixtures with bounded contained commands, cleanup after success/failure, and preservation of unrelated files.

### Validation

- Initial complete suite: 360 passed, two test-only assumptions failed. Repair made Log scroll below the initial viewport; failed JobView metadata retains a planned output path without claiming completion.
- Correct the layout test to perform actual wheel scrolling and require Log/Clear log reachability at minimum size. Correct the failure test to require failed phase and absent final output rather than absent planned-path metadata. No production behavior changed for these corrections.
- Final complete suite: 364 passed, zero failures/warnings. Generated FFmpeg tests prove reduced brightness variation, block-boundary energy, and flat-patch noise while retaining useful coarse edges; Deshake tests all four ranges for frame/geometry preservation and nonblank detail.
- A combined all-filter source passes real queue conversion and full video decoding with preserved dimensions/frame count and original bytes. An induced unknown filter produces explicit failure, immutable repair settings, named diagnostics, no final/temporary output, preserved unrelated data, and successful owned-root cleanup.
- Pure/headless coverage checks defaults, numeric bounds, every filter combination, software-before-CUDA ordering, every codec/backend argument contract, actual checkbox interaction, immutable setting copies, and minimum-size scrolling.
- Authoritative rereads verified settings/defaults, shared composition, CPU/NVIDIA wiring, failure reporting, UI placement, generated fixtures, and corrected tests. No desktop/audio capture, network installation, driver/security change, MiniGit modification, or cleanup of existing releases/recovery folders occurred.

### Remaining work

T15 subjective quality, camera-shake improvement, fine-detail preservation, physical-GPU performance, and compatibility with other trusted FFmpeg copies remain in its To test context. Automated coarse-edge and generated-pattern evidence is not universal restoration acceptance. T18 is the remaining eligible independent implementation task.

## 2026-11-08: T15, T16, T17, T18, T19 Session 1 implementation checkpoint and inline drop hint

### Outcome

Implemented the final independent task, T18. All implementation work in the current queue is now verified; the five open parents retain only their task-owned grouped native review protocols. T15.1/T15.2/T15.3/T15.4/T15.5 and T16.1/T16.2 are complete. The authoritative backlog contains no Bug Reports or additional unblocked tasks.

### Changes

- Move the orange drop hint into the Convert/Record navigation row, with twelve logical pixels of additional spacing to the right of Record and centered vertical alignment.
- Use the compact text Drop files anywhere to convert so the row fits the minimum width; preserve the fuller program-window wording in its tooltip. Reduce the heading font by one logical point, respecting the Body-size floor.
- Remove the obsolete separate headline section/dividers. Preserve Convert-only visibility, recording-active warning, tab activity outlines, and unchanged file-drop/media admission.
- Complete the session's independent implementations: bounded opt-in watchfolders, Processing unit dropdown, enlarged centered resize acknowledgement, all optional Repair filters, and inline drop hint. Earlier entries record their detailed outcomes.
- Keep pending T16/T17/T19/T15/T18 interaction and quality protocols in their owning To test contexts instead of interrupting implementation for ordinary approval.

### Validation

- Final source check and deployable build: zero errors/warnings. Final complete suite: 364 passed, zero failed, ignored, measured, filtered out, or warnings.
- Updated headless header coverage verifies right-of-Record spacing, vertical alignment, one-line minimum-width fit, font/color, shared-row divider placement, and Convert/Record/Convert visibility transitions. Existing media/admission/activity and generated repair/watchfolder regressions remain passing.
- Authoritative source rereads verified the final navigation render path and regression assertions. A fresh complete backlog read confirmed the five remaining items all have pending native protocols, all technical children are struck, and Bug Reports is empty.
- No desktop/window/microphone capture, network installation, driver/security change, MiniGit modification, or cleanup of existing releases/recovery folders was performed. Automated packaging output remained owned and temporary.

### Remaining work

Only the grouped native review remains: T17/T18 compact presentation, T19 resize popup, T16 watchfolder interaction/playback, and T15 representative restoration quality/performance. No further independent implementation is selected from the current authoritative queue. Parent tasks remain open until their required review is resolved; prior accepted base workflows are not reopened.

## 2026-11-09: T20, T21 Slider defaults, approved CPU NNEDI profile, and implementation continuation

### Outcome

Added T20 and T21 through backlog operations and captured their approved requirements. Andreas explicitly requested continuing T21 implementation and notifying him when a working build is ready for his performance test. NNEDI implementation has not started; this entry records a coherent requirements checkpoint before rollover after the reported conversation hard limit.

### Changes

- T20 requests half-size visible slider knobs, default-position arrows, Quality ranges/defaults H.264 20-30/default 23, HEVC 22-35/default 28, and AV1 28-45/default 32. GPU Speed defaults to the slowest supported preset/p7 or equivalent; CPU Speed defaults to fast. Output-format or processing-unit changes reset all three visible sliders once, with Size derived from the default Quality/Speed pair.
- T21 requires automatic CPU NNEDI deinterlacing for interlaced conversion sources at double frame rate while retaining the selected CPU/GPU encoder, playback duration, audio synchronization, safe outputs, and immutable job settings. Progressive sources remain unchanged; recording is not altered.
- Approved starting profile: nsize=s32x4, nns=n64, qual=slow, etype=abs, pscrn=new, verified field order, and explicitly validated nnedi3_weights.bin. NNEDI quality is independent of encoder presets.
- Store implementation intent in T21 Design, approved settings in Decisions, and the user's later performance comparison in To test. The performance protocol is not a prerequisite for coding.
- Correct the overly conservative earlier interpretation that routine cosmetic review makes all remaining work blocked. T20/T21 are independent implementation work; T21 is now selected by the current conversation.

### Validation

- Backlog operations confirmed task/context changes; authoritative reads confirmed T21's approved profile and pending performance protocol.
- No production code changed, no NNEDI build was produced, and no tests were rerun for these context/documentation changes. The last implemented-code checkpoint remains the clean deployable build and complete 364-test pass.
- Actual installed NNEDI support, weights availability, generated-media behavior, and performance remain unverified. No prerequisite download, physical capture, or security change was performed.

### Remaining work

Resume T21 in a fresh session: inspect authoritative implementation state, decompose concrete work, implement and verify the approved profile, and prepare the deployable build. Notify Andreas when an operational NNEDI build is actually ready; if a required prerequisite is missing, report it precisely without claiming readiness. Preserve the independent T20 task and existing task-owned review context.

## 2026-11-09: T21, T21.1, T16 Bounded source inspection and watchfolder finalization-race correction

### Outcome

Completed T21.1 and marked it struck through the backlog operation. The latest deployable build passed without errors/warnings. The complete final suite passed 382 tests, zero failed, ignored, measured, filtered out, or warnings. T21 is not yet ready for the user's performance test: runtime NNEDI integration, weights/support validation, and double-rate conversion verification remain T21.2/T21.3.

### Changes
- Add cancellable bounded subprocess execution with owned process-tree termination and collection of both pipe-reader results on cancellation, timeout, and normal completion.
- Add content-based source inspection of at most 180 decoded frames per beginning/middle/end window, at most three windows, 30-second per-window and 90-second aggregate process budgets. Decode/filter work is single-threaded and diagnostics remain bounded. Native process creation and filesystem calls are cooperative, not strict wall-clock guarantees.
- Require agreeing single-/multi-frame evidence for progressive or top-/bottom-first classification. Keep mixed, possible repeated-field/telecine, and inconclusive outcomes explicit; one metadata flag cannot authorize deinterlacing. Accept complete zero-frame idet contexts beside one nonempty context without merging or replacing multiple nonempty summaries.
- Fix an observed watchfolder race: generated temporary/final file entries are excluded before path metadata inspection, so a Converter-owned temporary disappearing during finalization does not stop monitoring. Continue traversing actual directories with similarly prefixed/suffixed names and retain genuine scan-error reporting.
- Increase only the controlled jobs test helper's completion wait from ten to forty seconds after a two-subprocess fixture exceeded the old bound under concurrent generated-media load. No production conversion/GPU timeout was changed.

### Validation
- Generated media verifies both field orders despite progressive flags, smooth progressive motion despite false TFF flags, ambiguous jagged progressive content, featureless frames, and independent beginning/middle/end sampling.
- Parser/cancellation fixtures verify malformed/duplicate/oversized/inconsistent evidence, missing summaries, zero-frame contexts, cancellation before spawn, and active cancellation with process/reader cleanup. Owned media fixtures preserve source/unrelated files and clean their roots after success and induced failure.
- Initial failures exposed zero-frame context handling and an incorrect assumption that a jagged synthetic progressive pattern would classify positively as progressive. Preserve that pattern as an explicit mixed/no-authorization regression and add a separately positively detected smooth progressive fixture.
- A later suite exposed the watchfolder temporary-finalization race; targeted directory-name and concurrent temporary-churn regressions now pass alongside the original watchfolder integration.
- Serialize this new module's real-media subprocess operations and bound their decoder/filter/fixture-encoder threads after concurrent fixture load exposed an existing legacy GPU probe's short timeout. No GPU deadline, driver, or security setting was changed. Final suite: 382 passed without warnings.
- No desktop/window/microphone capture, prerequisite download, NNEDI weights installation, or cleanup of existing release/recovery folders occurred.

### Remaining work

Continue selected T21.2: validate the approved NNEDI profile and explicit weights, integrate source preparation once per queued job before backend attempts, and preserve CPU/GPU encoding, Repair/resizing, timing, cancellation, and safe outputs. T21.3 owns actual double-rate media/audio and operational-readiness evidence. T20 remains independent eligible work; existing review contexts remain task-owned.

## 2026-11-09: T20, T20.1, T20.2, T21, T21.2, T21.3 Session 2 completion and prerequisite checkpoint

### Outcome

Completed T20 and both children through backlog operations. T21 runtime integration is implemented, but T21.2/T21.3 remain open because trusted NNEDI weights are absent. Converter 0.1.60 deployable build passed without errors/warnings. Final verification passed 402 library tests and failed only the retained missing-weights readiness test, with zero ignored/measured/filtered-out tests or warnings. The full suite is not green; later binary targets were not reached after the library failure.

### Changes

- Prepare source evidence once per job before backend attempts. Confirmed interlaced inputs require the approved CPU NNEDI profile before Repair/resizing while retaining selected encoders, immutable settings, passthrough timing, cancellation, and original/no-overwrite safety. Progressive inputs pass unchanged; mixed/possible-telecine/inconclusive evidence leaves inputs undeinterlaced with explicit status.
- Validate supplied weights structurally, record a SHA-256 fingerprint, and retain a Windows read lock throughout the job. These checks are not publisher authentication. A generated four-input/eight-output support probe must succeed before interlaced encoding.
- Implement Quality ranges/defaults H.264 20-30/23, HEVC 22-35/28, AV1 28-45/32; GPU slowest presets and CPU fast, with AV1 cpu-used 6. Codec/backend/GPU-brand changes reset visible controls once without changing admitted snapshots.
- Halve visible knob radius to 4.5 logical pixels while preserving 36x160 input regions, font/frame geometry, and whole-value gestures. Independent arrows mark scenario defaults and stay fixed during manual movement.
- Correct obsolete quality/default/discrete-position test expectations. GPU smoke now follows the application's current codec-aware H.264 route rather than the separate legacy eight-second API; no production GPU timeout was changed.

### Validation

All T20 model, encoder, marker/clip/knob, pointer/keyboard, scenario-reset, same-frame caption, snapshot, minimum-layout, folder/watchfolder, and recording-isolation checks passed. NNEDI structural/argument/Windows-lock/cancellation/once-only-preparation checks and real progressive/ambiguous queue conversions passed. Synthetic weights prove contracts, not operational NNEDI quality. Authoritative rereads verified production changes. No physical capture, prerequisite download, driver/security change, or cleanup of existing releases/recovery files occurred.

### Remaining work

The sole failure reports missing nnedi3_weights.bin, required beside Converter.exe or in the project root for development/tests, with length 13,574,928 bytes. No weights were downloaded or substitute algorithm used. T21.2 To decide and T21.3 To test preserve this blocker; actual selected-FFmpeg NNEDI operation, doubled-frame/audio output, and performance readiness remain unverified. The parent's performance review is not ready.

Session 2 received both soft and hard addon limits. Complete only bookkeeping, save the authoritative Session handoff last, then roll over. The next session must reassess remaining review-only tasks without treating optional cosmetic feedback as a mandatory blocker or repeating unchanged tests.

## 2026-11-09: T17, T18, T19, T16, T15, T21, T21.2, T21.3 Session 3 review reconciliation and blocked-work checkpoint

### Outcome

Completed T17, T18, and T19 through backlog operations after verifying that their only remaining gate was optional cosmetic review, not unfinished implementation. Cleared their redundant To test bodies and recorded task-owned verification. The remaining open work is genuinely blocked: T16 native watchfolder workflow/playback, T15 representative restoration quality/performance, and T21 trusted weights followed by operational NNEDI verification and the later offered performance comparison.

### Changes

Rechecked Processing unit selection and integration in src/backend_selection.rs and src/app.rs, inline navigation hint placement/font/visibility in src/app.rs, and resize-notice dimensions/centering/cause gates in src/recording_resize_notice.rs. Preserved requested behavior and existing code unchanged. Narrowed and grouped T16/T15 protocols to substantive remaining acceptance, excluding optional cosmetic approval. Updated PROJECT.md and ACCEPTANCE.md to distinguish completed presentation work from genuine blockers. A current complete backlog read confirmed no Bug Reports, Ideas, Suggestions, or additional independent tasks.

### Validation

Authoritative source matches the implemented presentation requirements and existing actual-click, priority, unavailable-choice, snapshot, minimum-layout, modal-dimension, acknowledgement, and cause/output-gating regressions. Their deployable builds and historical complete 350/364/382-test checkpoints remain recorded above. Latest code checkpoint remains Converter 0.1.60: deployable build passed without errors/warnings; 402 library tests passed and only the missing-weights operational-readiness test failed, with zero ignored tests or warnings. The full current suite is not green; later binary targets were not reached.

No code changed, no build or test was repeated, and no new native appearance or physical-device acceptance is claimed. Inspected current NNEDI lookup/validation/profile source without rerunning the known absent-prerequisite failure. No weights acquisition, activation, physical capture, driver/security change, or cleanup of pre-existing release/recovery material occurred.

### Remaining work

Retain T16/T15's compatible focused native review in their owning To test contexts. Retain T21.2's trusted-weights supply/acquisition decision and T21.3's prerequisite-dependent generated-media verification; the parent's offered performance test is not ready. Do not remove/ignore the readiness gate or manufacture acceptance. With every remaining task blocked and Bug Reports empty, save the authoritative Session handoff as the final project mutation, then stop full automation with reason blocked.

## 2026-11-09: T16, T15, T21, T21.2 Native watchfolder acceptance and candidate weights source

### Outcome

Andreas reported T16 checked OK. Cleared its completed To test body, marked T16 complete through the backlog operation, and recorded task-owned Verification. T15 Repair acceptance remains unresolved. Andreas's tentative GitHub releases-page suggestion is recorded as a candidate NNEDI weights source under T21.2, not acquisition authorization or a passed Repair test.

### Changes

Updated PROJECT.md and ACCEPTANCE.md to reflect T16 user acceptance and distinguish the remaining T15 review from the T21 prerequisite decision. Replaced T21.2 To decide with the pending explicit source/supply decision and preserved the existing prerequisite and verification boundary. No prerequisite was acquired or installed.

### Validation

This records user acceptance on his tested setup, not an independently observed exhaustive watchfolder test. No production code changed; no build or unchanged test was repeated. Existing Converter 0.1.60 build remains successful without errors/warnings. The latest library run remains 402 passed with one missing-weights readiness failure; the complete suite is not green and later binary targets were not reached. No operational NNEDI or performance-ready build is claimed.

### Remaining work

T15 retains its representative restoration quality/performance protocol. T21.2 awaits explicitly supplied trusted weights or approval of acquisition from the proposed source, followed by T21.3 operational double-rate/audio verification and only then the parent's offered performance comparison. Full automation was already stopped; this acceptance update does not restart it. Refresh the authoritative Session handoff after all bookkeeping changes.

## 2026-11-09: T21, T21.2, T21.3, T21.4, T15 Embedded weights and operational NNEDI readiness

### Outcome

Andreas approved personal single-EXE embedding/extraction and supplied nnedi3_weights.bin at the project root. Completed T21.4, T21.2, and T21.3 through backlog operations. Converter 0.1.61 deployable build and the final complete suite passed without errors/warnings: 415 passed, zero failed, ignored, measured, or filtered out. Parent T21 is now ready for the offered representative quality/performance review; T15 remains separate restoration acceptance. Full automation was not restarted.

### Changes

Embed the exact-length root asset with include_bytes and build change tracking. Add exclusively reserved runtime extraction, exclusive file creation, cancellable bounded writes, structural validation and embedded-to-extracted SHA-256 equality, retained Windows read locking, and owned-only non-recursive cleanup. Remove runtime external-weights lookup. Close support/encoder/process/reader/file handles before explicit cleanup, retain preparation diagnostics on cancellation, report cleanup errors, and preserve unexpected contents. Keep scope guards for unwinding without promising crash/power-loss recovery. The root asset is a build input, not a deployed prerequisite.

Preserve the approved profile, conservative content/field-order decisions, CPU NNEDI before Repair/resizing, selected CPU/GPU encoding, passthrough timing, immutable controls, no-overwrite outputs, and recording isolation. Clear T21.2's resolved acquisition decision and T21.3's completed technical protocol; retain only the parent's now-ready native review. Update T15's compatible review grouping without reopening accepted T16. Update PROJECT.md, README.md, and ACCEPTANCE.md.

### Validation

Ten new extraction tests pass exact bytes/fingerprint, preservation of external/unrelated files, concurrency, collision refusal, cancellation before/during writing, induced partial-write/structural/hash failures, Windows deny-write/delete lifetime, unwind cleanup, and explicit non-recursive cleanup failure. Actual exact-profile support probes and all four interlaced queue fixtures pass both field orders, 25-to-50 and 29.97-to-59.94 progressive output, exact source-to-doubled-output counts, full audio/video decoding, bounded duration/A/V differences, progressive geometry, enabled Repair composition, originals, and runtime cleanup before completion. Progressive/ambiguous pass-through and controlled every-codec/backend argument, fallback, snapshot, cancellation, and recording-isolation tests pass. Portable smoke stays within its exclusively owned temporary output and later binary tests are included in the final pass.

The first operational attempt passed 412 library tests but failed an observer-count assertion: limiting output to three frames still allowed showinfo to observe a fourth upstream frame. Trim before showinfo retains the exact three-frame/progressive-geometry assertion. The next attempt again passed 412 and exposed 118 rather than 120 fractional-rate frames. Correct finite fixture generation to use passthrough timing without shortest-stream truncation, and assert the full input frame count before requiring exactly doubled output. No count/timing assertion was relaxed and no production code changed after the deployable build. Final full suite passed 415 without warnings. Authoritative rereads verified production wiring, extraction/cleanup, test modules, and corrected fixture/count logic. No additional release build or unchanged test rerun is warranted for documentation updates.

### Remaining work

Only parent T21's representative native quality/performance comparison and T15's restoration review remain. Their compatible protocols are task-owned; NNEDI missing-weights/support/generated-media blockers are resolved. The user-supplied asset and personal packaging approval do not establish redistribution licensing or publisher authentication. No download, plugin installation, physical capture, driver/security change, or cleanup of existing releases/recovery folders occurred. Save the authoritative Session handoff after final bookkeeping.

## 2026-11-09: T22, T22.1, T22.2, T23, T24 Log buttons and soft-limit continuation checkpoint

### Outcome

Completed T22.1 through the backlog operation. Copy log now replaces the Log heading, with the sole Clear log immediately to its right instead of beside Cancel. Converter 0.1.62 build passed and was deployed/launched. Final complete suite passed 421 tests, zero failed, ignored, measured, filtered out, or warnings. T22.2 height remains unimplemented. Preserve the independently user-authored T23 Monitor folder relocation. Captured the latest explicit caption/Repair request as MiniGit-assigned T24 with task-owned Design.

### Changes

Add src/conversion_log.rs for complete retained job/status/path/progress/duration/fallback/encoder-diagnostic text and current conversion/worker errors, independent of collapsed visual sections. Emit only the standard local clipboard command on explicit Copy; do not mutate jobs or transmit data. Retain the existing terminal-only clear operation, active/queued jobs, Cancel, and progress/count display. Disable empty Copy unless an error can be copied. Update the application layout regression to expect Copy log rather than the removed heading. Scope the JobPhase import to tests after the initial production build reported it unused.

Decompose T22 into the completed buttons child and independent pending viewport child. Record T24's requested parentheses for live native Quality/Speed values and Repair below all three sliders in two columns: Deflicker/Deblock, then Denoise/Deshake. Do not implement new work while reaching the reported soft-limit checkpoint. Update PROJECT.md, README.md, and ACCEPTANCE.md.

### Validation

Six new headless tests pass complete ordered Unicode/multiline content across all phases, actual Copy clicks with exactly one matching clipboard command and no clear/mutation, error-only copying, empty/idle no-copy behavior, terminal-only Clear readiness, and application button order/unique placement/no old heading at minimum/enlarged sizes. Existing queue-clear/cancel/media/NNEDI/portable regressions pass. The initial deployable build reported one unused-import diagnostic, repeated in the summary count; the import-only correction was followed by the clean complete 421-test run. No additional deployable build is necessary to change that nonbehavioral import. Authoritative rereads verify formatter, clipboard gates, and application clear/cancel integration. No native clipboard-read test, physical capture, download, driver/security change, or cleanup of existing release/recovery material occurred.

### Remaining work

The addon reported soft limits twice. Finish only final bookkeeping and the authoritative handoff, then use the authorized rollover without expanding implementation scope. Next explicitly requested work is T24; T22.2 and T23 remain independent eligible backlog work. T15/T21 retain only their compatible substantive native review protocols. No build/test/activation is in flight. Do not repeat the successful 421-test suite or rebuild documentation-only updates.

## 2026-11-09: T24, T22, T22.2, T23, T25, T15, T21 Session 4 presentation completion and verified review checkpoint

### Outcome

Completed selected T24, then independent T22.2/parent T22 and T23. Completed the newly observed test-only T25 correction. Converter 0.1.64 deployable build passed without errors/warnings; final complete suite passed 427 tests, zero failed, ignored, measured, filtered out, or warnings. Only T15/T21 retain substantive native quality/performance protocols, updated and grouped for a later focused session.

### Changes

Parenthesize native accepted Quality/Speed captions with matching measured rows. Put two-column Repair below the complete slider group, preserving widths and readable controls/explanations. Capture finite central viewport height and content-relative header height so Log fills the remaining space with an eight-pixel margin and eighty-pixel minimum, without outer-scroll feedback. Preserve empty/short-log height and independent scrolling of retained/expanded content. Move and label Monitor folder below Include subfolders without changing watch readiness/confirmation/admission/cancellation.

T25 remains test-only: remove the probe test's unsupported ten-second total-native-launch assertion while retaining its 250-ms timeout outcome; allow forty seconds only during initial recording Preparing and retain ten-second post-preparation waits and all outcome assertions. Reserve recording fixture directories exclusively, retain ownership before canonicalization, and surface cleanup failures. Production media behavior, deadlines, containment, encoding, snapshots, output safety, and security settings are unchanged.

### Validation

T24's 0.1.63 build and final 423-test suite passed. Its initial suite had eight existing process/recording fixture timeouts plus two unused-assignment warnings; removing only those warnings produced a complete pass. The combined 0.1.64 suite again passed all presentation regressions but reproduced the same eight fixture failures without warnings. Source inspection established that native process creation occurs before Recording is published, not the specific OS delay cause. The scoped T25 correction then passed all 427 tests without warnings; it did not change production deadlines or recording outcome assertions.

New coverage paints every codec/backend/quality/preset caption, performs actual Repair checkbox/numeric/Deshake interactions, checks minimum/enlarged/resized layout and fixed slider positions, verifies footer margin and stable outer/inner Log geometry, expands diagnostics and reaches the last retained row, exercises Monitor folder confirmation/uncheck/disabled gates, and verifies fixture collision refusal plus normal/unwind cleanup with preserved unrelated files. Existing generated-media NNEDI/audio/Repair, fallback/snapshot/output, recording, clipboard/Clear/Cancel, watchfolder, and portable regressions pass. Authoritative rereads verified source regions. No production code changed after the 0.1.64 build; documentation does not warrant another build or unchanged test run.

### Remaining work

T15 and T21 require only their task-owned representative native reviews; optional appearance is not a blocker. No physical capture, download, prerequisite/driver installation, security change, or cleanup of pre-existing releases/recovery material occurred. No activation is pending.

## 2026-11-09: T16, T17, T18, T19, T20, T24 Completed backlog record recovery

### Outcome

Recovered completed records lost during MiniGit backlog mutations. Current authoritative BACKLOG had omitted the session-start Done T16/T17/T18/T19/T20 and newly completed T24, although the latter's verification/state operations had succeeded. A subsequent T24 context mutation returned item not found. No removal was authorized.

### Changes

Restored all five original completed subtrees/contexts from the session-start authoritative pack and reconstructed T24's completed Design/Verification using its existing ID. Used a narrowly SHA-gated structural repair, preserving current T15/T21 protocols, T22/T23/T25 records, and monotonic counters. Avoid further affected backlog UI serialization; use the same safe structural-repair route for the final Session handoff. PROJECT.md records the persistence warning.

### Validation

A fresh authoritative read confirmed restored T16/T17/T18/T19/T20 records, children, and original contexts. Backlog repair is documentation-only; the successful 427-test checkpoint remains unchanged. The bounded report_bug attempt targeting MiniGit was rejected by its unowned-cross-project gate, so no MiniGit bug ID was assigned and no MiniGit source changed. Do not claim the engine defect or reporting exception is fixed.

### Remaining work

MiniGit persistence/report-route investigation is blocked on its owning workspace and route access, outside this Converter instance. Preserve the observed missing-record/error evidence and verify T24 restoration before final handoff. Converter's only open tasks remain T15/T21 native review. Save the authoritative Session handoff as the final project mutation, then stop full automation as blocked without requesting those tests during automation.

Final read-back confirmed restored completed T24 with its Design/Verification and original ID, alongside restored original Done records and retained T22/T23/T25. PROJECT.md, README.md, and ACCEPTANCE.md additions were authoritatively reread and match the 0.1.64/427-test checkpoint and remaining native-review boundaries. The complete queue inspection found only open T15/T21, with completed children, empty Bug Reports/Ideas/Suggestions, and preserved counters. No further backlog UI mutation, code change, build, or test followed the recovery. Only final Session handoff replacement remains before the blocked stop.

## 2026-11-09: T15, T21 Compact Repair controls and user-approved Deblock retirement

### Outcome

Implemented the approved follow-up without restarting full automation. Repair retains its slider-aligned horizontal width and shrinks to a heading/two compact rows. Deblock is retired; each remaining value precedes adjacent left/right arrow buttons. Converter 0.1.65 deployable build passed without errors/warnings; final complete suite passed 426 tests without failures, ignored/measured/filtered-out tests, or warnings.

### Changes

Remove Deblock settings, defaults, validation, enabled names, filter generation, control, obsolete generated-media case, and block-only helpers. Preserve the historical T15.3 task ID with its retirement decision. Arrange Deflicker/Denoise then Deshake; remove visible explanations and Strength/unit prefixes. Retain hover units/ranges, numeric entry/dragging, bounded defaults, and immutable queued settings. Arrows use square minima equal to 1.5 checkbox-icon width, after the value in value [<] [>] order. Disabled and endpoint gates remain. Deshake direct entry normalizes to its existing sixteen-pixel steps.

Update remaining-filter combination/error and actual NNEDI/Repair fixtures, application layout assertions, T15/T21 owning contexts, PROJECT.md, README.md, and ACCEPTANCE.md. Use SHA-gated existing-context repair rather than the affected backlog UI persistence route; no new task ID or unrelated state was created.

### Validation

All eight remaining filter combinations preserve deterministic composition, CPU/CUDA resize/padding, codec/audio/output contracts, fallback, and immutable snapshots. Actual generated Deflicker/Denoise/Deshake, combined queue/full decoding, induced failure, NNEDI double-rate/audio composition, original protection, and owned cleanup pass. Headless UI tests verify 340/560-pixel widths, height below 100 logical pixels, no visible explanations/Deblock, font floors, inline geometry/arrow sizing, actual checkbox and both-arrow interactions through endpoints, disabled gates, independent values, and direct numeric entry including Deshake step normalization. Existing application minimum/enlarged slider alignment, Log/footer, recording, watchfolder, and portable regressions pass.

The first complete attempt passed 423 library tests and failed only a synthetic Deshake opposite-arrow click before its next-frame enabled hit state refreshed. A test-only settling frame corrected the sequence without weakening assertions or changing production code after the deployable build. Final complete suite passed 426 without warnings. The count decreased by one because the retired Deblock-only media test was removed, not skipped. Authoritative rereads verified all production edits and the test helper correction. No extra build or unchanged test repetition is needed for documentation.

### Remaining work

T15 retains representative restoration/detail/stabilization/performance acceptance for the three remaining filters; T21 retains its offered NNEDI quality/performance comparison. Optional appearance feedback is not a blocker. No native subjective appearance, physical capture, download/installation, driver/security change, or full-automation restart is claimed.

The current supplied backlog's Done section was empty at the start of this follow-up, despite the previous session's verified recovery; no intervening mutation was observed, so no new cause is asserted or historical IDs recreated speculatively. Preserve the existing MiniGit persistence warning and current structure/counters. Refresh the authoritative Session handoff after final read-back as the final project mutation.

## 2026-11-09: T15, T21 Session 5 authoritative queue and blocker verification

### Outcome

Resumed full automation in Session 5 and inspected the complete current queue, Session handoff, PROJECT.md, TREE, and recent HISTORY.md. Only T15 and T21 remain open, with every implementation child complete and empty Bug Reports, Ideas, and Suggestions. Both parents are blocked solely on their existing representative native quality/performance reviews; no useful independent unblocked implementation remains.

### Changes

Reconcile the continuation snapshot with this resumed automation session rather than retaining the previous specific-session status. Preserve both owning To test protocols, their compatible review grouping, task states, counters, historical child IDs, and the supplied empty Done section. Do not speculate about or reconstruct missing historical records. Preserve the MiniGit persistence/report-route warning and avoid its affected backlog serialization route.

### Validation

Fresh authoritative source confirms Cargo version 0.1.65, the three-filter Repair settings/validation/composition with Deblock absent, embedded NNEDI extraction wiring, and the exact approved NNEDI profile with explicit field order. Source file identities match the supplied TREE. Recent HISTORY.md confirms the successful deployable build and complete 426-test checkpoint, including the final test-only settling correction and its evidence boundaries. No code changed, no build or unchanged tests were repeated, and no physical capture, installation, security change, or activation occurred.

### Remaining work

T15 requires representative restoration/detail/stabilization/compatibility/performance acceptance; T21 requires the offered representative NNEDI double-rate quality/timing/audio/performance comparison. These remain in task-owned To test contexts for a later focused review; optional cosmetic feedback is not a mandatory gate. MiniGit persistence/report-route investigation remains outside this owning Converter workspace. Save the refreshed Session handoff as the final project mutation, then end full automation as blocked without requesting tests during automation.

## 2026-11-09: T15, T21 Preferred two-pass stabilization and explicit NNEDI checkpoint reconciliation

### Outcome

Reconciled the chat-only v0.1.68 handoff against newer authoritative source instead of restarting the persisted v0.1.65 review. Preserved explicit Auto/TFF/BFF selection and conservative automatic classification. Implemented preferred vidstabdetect/vidstabtransform stabilization with zoom=0:optzoom=1, one final resolution resize/no padding, and explicitly logged Deshake fallback only when required vid.stab filters are missing. Converter 0.1.72 deployable build passed without errors/warnings. Final complete suite: 456 passed, zero failed, ignored, measured, filtered out, or warnings.

### Changes

Prepare motion data once before encoder attempts, with identical upstream NNEDI/Deflicker/Denoise processing in analysis and encoding. Preserve selected encoders/codec/controls/audio and immutable settings through retries. Use fresh owned motion storage, generated relative filter filenames, retained Windows read locks, cooperative cancellation, bounded analysis/motion data, and explicit non-recursive cleanup before NNEDI storage is released. Preserve originals and no-overwrite output finalization. Only confirmed missing filters authorize fallback; analysis errors remain explicit failures.

Correct capability parsing for two- and three-character filter flag formats without weakening exact-name or route assertions. Pin final filter/source/override/weights/stabilization evidence within an 8-KiB/32-line preparation header and the existing overall 16-KiB/64-line log bounds, so verbose encoder output cannot evict it. Retain explicit truncation notices.

Keep Deblock removed. Deshake's existing pixel range applies only to fallback, not vid.stab smoothing. Adjust only three completion-smoke fixture budgets from fifteen to sixty seconds; retain their assertions and the dedicated 250-ms timeout test. Retain ownership before fallible NNEDI fixture canonicalization. No production process timeout or security setting changed.

### Validation

All 456 tests passed, including the final binary/portable targets. Controlled regressions verify disabled behavior, filter discovery/fallback/error boundaries, cancellation, motion reuse and encoder-argument retention, environment/directory checks, collisions, locks, unwind cleanup, preservation of unexpected contents, and UTF-8/line/byte-bounded pinned evidence under diagnostic flooding.

Actual generated queue tests on the existing supplied FFmpeg verify the vid.stab route together with automatic interlaced field orders and forced TFF/BFF, both doubled-rate examples, exact frame counts, complete video/audio decoding, timing/synchronization bounds, SAR 16/15, no extra crop/padding, original/unrelated-file preservation, and owned runtime cleanup before completion. Authoritative rereads verified the pipeline integration, retained-evidence bounds, route assertions, explicit override snapshots, Cargo version, and fixture ownership. No source changed after the successful build/test checkpoint.

### Remaining work

T15/T21 remain open for Andreas's representative native quality/performance review, including visible edge fill/zoom/detail, stabilization, selected physical GPU, doubled-rate playback, duration, and audio synchronization. The reported Canon clip remains Mixed in Auto according to the supplied handoff; explicit TFF is a user override, not an automatic detector fix. Neither stabilization quality nor automatic deinterlacing is described as fixed. Clarify whether deblock stab requested restoring Deblock before implementing any restoration. Preserve the MiniGit persistence/report-route warning, current counters/subtrees, and supplied empty Done section. No installation, driver/security change, physical capture, or full-automation restart occurred.

## 2026-11-09: T15, T21 Live stage-aware progress for stabilization analysis and encoding

### Outcome

Implemented Andreas's request to make the preparatory/multiple-pass work visible in the conversion bar. Converter 0.1.73 deployable build passed without errors/warnings; final complete suite passed 467 tests, zero failed, ignored, measured, filtered out, or warnings.

Andreas's submitted v0.1.72 Job 9 log confirms forced TFF CPU NNEDI with retained h264_nvenc and log-reported progressive 50-fps/312-frame output over 6.24 seconds, alongside Denoise/vid.stab. The log's encoder-pass speed/time is not whole-job throughput including preparation/analysis. Auto remained Mixed/25 fps in earlier submitted jobs. Native playback quality, audio synchronization, stabilization/edge fill, and performance acceptance were not reported as passed.

### Changes

Add a bounded live progress tap for stdout progress records and stderr duration metadata without stopping pipe draining at retained-output limits. Publish latest snapshots during existing process polling, outside pipe-state locks; preserve ordinary unobserved runner behavior, containment, cancellation, capture bounds, and all existing timeout budgets. Request informational diagnostics for stabilization analysis duration.

Track active work separately from raw encoder JobView telemetry, scoped to job identity. Show preparation/support checks, Pass 1/2 analysis, Pass 2/2 encoding, and finalization/owned cleanup. Weight analysis and encoding equally when there are two actual passes, explicitly as work rather than time/ETA. Unknown durations/preparation remain indeterminate; disabled/fallback stabilization keeps one encoding pass. Retain progress peaks on retries, label retries, reject stale job updates, distinguish Analysis speed from Encoder speed, and cap running/finalization progress at 99%.

### Validation

All 467 tests passed, including existing generated NNEDI/vid.stab/audio/SAR and cleanup, output safety, recording, clipboard, layout, and portable targets. Eleven new tests cover live callbacks before exit and cancellation, bounded/partial/oversized telemetry, stage weighting, unknown duration, retry peaks, raw telemetry isolation, cross-job guards, completion/failure boundaries, and actual headless bar/label/speed rendering. Authoritative rereads verified Cargo version, UI integration, per-job initialization/callbacks, encoding/finalization transitions, and observed/unobserved runner cleanup paths. No source changed after the successful build/test checkpoint.

### Remaining work

T15/T21 retain substantive representative native quality/performance reviews. Andreas may rerun the same TFF/Deshake clip with unchanged FFmpeg/GPU/codec settings to observe live pass progress; optional presentation feedback is not an additional cosmetic completion gate. Do not describe Auto detection, stabilization, visible edge fill, or representative performance as fixed. Keep Deblock removed pending clarification. Preserve MiniGit persistence/report-route warnings, counters/subtrees, and the supplied empty Done section. No prerequisite/driver installation, security change, or automated physical capture occurred.

## 2026-11-09: T21 Forced TFF deinterlacer comparisons

### Outcome

Added explicit double-rate TFF comparison choices for CPU bwdif, NVIDIA bwdif_cuda, and Intel deinterlace_qsv. Existing Auto and CPU NNEDI TFF/BFF behavior remains unchanged. Converter 0.1.75 build completed with zero errors/warnings; the final complete suite passed 473 tests, zero failed, ignored, measured, filtered out, or warnings. The final queue-mutability correction was test-only.

### Changes

Repair stores the selected method in immutable conversion settings. The dropdown adds BWDIF TFF, BWDIF CUDA TFF, and QSV TFF. Each requested method must pass a bounded generated-frame probe producing eight output frames from four inputs before source conversion. GPU routes upload frames and download them before the existing Repair/resizing pipeline. QSV explicitly sets TFF frame flags before upload and uses advanced mode. Selected codec/encoder/audio remain independent; encoder fallback does not substitute a different deinterlacer. Alternative methods require no NNEDI weights and introduce no installation or download.

Andreas's native QSV log exposed an unsupported rate option in the initial implementation. Removed that option while retaining mandatory four-to-eight-frame verification. That error established a configuration defect, not unavailable Intel hardware. The new media test's immutable queue binding initially prevented test compilation; corrected it to mutable without changing production behavior.

### Validation

Five new pure tests cover forced filter contracts, composition/timing and encoder/audio preservation, conflicting hardware/rate/duplicate-filter rejection, cancelled preparation, and snapshotted settings with TFF-only alternatives. The existing actual dropdown test now clicks all six choices at compact and enlarged widths and returns to Auto. One new generated-media test runs real CPU BWDIF queues at both double-rate examples, including Repair/vid.stab composition, full video/audio decoding, frame counts, timing, progressive geometry/SAR, input/unrelated-file preservation, occupied-output preservation, and owned fixture cleanup. Existing NNEDI, stabilization, recording, progress, output-safety, and portable regressions pass.

### Remaining work

Retry corrected QSV and compare the requested methods on disposable copies with identical encoder/codec/resolution/Quality/Speed/audio and Repair settings. Successful physical CUDA/QSV deinterlacing and representative quality/performance are not established by the automated suite. Andreas reported general improvement before requesting comparisons, but no detailed comparative acceptance was supplied. Auto's Mixed classification for the Canon clip is unchanged. Discussed vid.stab smoothing and fixed/adaptive automatic zoom; no smoothing or zoom-setting change was requested or implemented at this checkpoint. Keep T15/T21 open for substantive remaining review and preserve the MiniGit persistence/report-route warning.

## 2026-11-10: T15, T21 Smoothing control and additional GPU deinterlacer comparisons

### Outcome

Changed the exposed Deshake value to vid.stab smoothing, default 25. Added explicit Intel and AMD Vulkan BWDIF TFF comparison choices and reduced QSV's upload pool in response to the reported texture-allocation failure. Latest build completed with zero errors/warnings. Final complete suite passed 474 tests, zero failed, ignored, measured, filtered out, or warnings.

### Changes

RepairSettings.deshake_smoothing is snapshotted with conversion settings, defaults to 25, and accepts integers 0-100. Numeric entry and adjacent arrows now control that value in steps of one, not the legacy pixel search/crop range. PreparedStabilization retains the smoothing snapshot and composes smoothing with zoom=0:optzoom=1, preserving one final resize/no padding. Legacy fallback retains its internal pixel setting and explicitly reports that it cannot apply vid.stab smoothing. No adaptive-zoom or detector change was made.

Intel VK TFF and AMD VK TFF use bwdif_vulkan with explicit send_field/tff/deint=all. Vulkan initialization selects a device by the corresponding Intel or AMD name substring instead of silently using device zero. Frames upload as yuv420p and return to software before the existing Repair/stabilization/resizing pipeline. Each selection still requires actual selected-FFmpeg four-to-eight-frame processing before conversion. Unsupported devices/filters fail without changing vendor, algorithm, or selected encoder.

Andreas's v0.1.76 QSV log failed while creating/uploading hardware frames with error 80070057, before output frames were produced. Reduced hwupload extra_hw_frames from 64 to 16 as a targeted resource-allocation correction. QSV remains Intel's separate advanced deinterlacer, not BWDIF. The error does not establish a driver defect, and successful corrected hardware operation is not yet reported.

### Validation

Added smoothing default/bounds/snapshot/fallback-independence checks, updated real dropdown/numeric/arrow interaction tests, and verified explicit smoothing in the transformed graph. An obsolete fallback-text assertion initially failed; updated it to require both the legacy route and the explicit unavailable-smoothing notice. The complete suite then passed 474 tests.

Expanded existing comparison tests across CPU BWDIF, NVIDIA CUDA, QSV, Intel Vulkan, and AMD Vulkan for method snapshots, TFF-only validation, device arguments, upload/download composition, encoder/audio/path preservation, cancellation, and conflicting timing/device rejection. Actual dropdown tests select both new Vulkan options at compact and enlarged widths. The final complete suite again passed all 474 tests without warnings, including existing generated CPU BWDIF/NNEDI/vid.stab/audio/SAR and owned-cleanup regressions.

### Remaining work

Native retry is needed for corrected QSV and Intel Vulkan. Andreas cannot currently test AMD; no AMD hardware-operation or subjective quality/performance acceptance is claimed. Preserve originals and use disposable comparison locations with other settings fixed. Automatic Mixed-to-TFF handling and automatic BWDIF device priority were discussed but are not implemented by these manual-comparison changes. Auto remains conservative NNEDI; do not claim detector improvement. T15/T21 retain substantive native review, and the MiniGit persistence/report-route warning remains unresolved.

## 2026-11-10: T21 Automatic BWDIF, audio selection, and H.264 High Profile

### Outcome

Converter 0.1.80 build completed without errors/warnings. Final complete suite passed 490 tests, zero failed, ignored, measured, filtered out, or warnings. Added opt-in automatic all-BWDIF backend selection, repaired first-audio-stream selection, and explicitly requested H.264 High Profile without changing existing quality/speed controls. No production change followed the successful build/test checkpoint.

### Changes

Auto BWDIF inspects field order, retains confirmed TFF/BFF, and explicitly assumes TFF for Mixed under Andreas's approved policy. Progressive, possible-telecine, and inconclusive results remain unchanged. It tries NVIDIA Vulkan, AMD Vulkan, Intel Vulkan, then CPU BWDIF, requiring actual four-to-eight-frame support validation and logging failed candidates. BWDIF Auto TFF bypasses classification with the same backend order. Existing Auto remains conservative CPU NNEDI; existing explicit comparison choices remain fixed-route. Selected encoding is independent. Fallback covers readiness probes, not GPU failure later during full conversion.

Andreas's v0.1.77 Intel Vulkan log reported VK_ERROR_DEVICE_LOST during hardware-frame allocation. This establishes an unusable route in that attempt, not the underlying driver/FFmpeg cause. QSV's earlier reduced upload pool remains a correction attempt without confirmed native success. No driver or security changes were made.

Andreas's v0.1.78 MPEG log showed progressive samples but failed NVIDIA, Intel, and CPU conversion because the first mapped audio stream was undecodable DTS with zero channels. Another listed stream was MP1 mono. Added src/conversion_audio.rs: bounded complete input discovery, up to sixteen audio candidates, and actual decoding of up to eight frames to choose the first candidate producing nonempty audio. A successful short track is accepted. Selection occurs once on the worker before source/filter preparation and output reservation, is pinned to executable/input, maps the selected absolute stream mandatorily, and is reused across encoder attempts. Remove sound bypasses audio inspection. A complete listing with no audio permits video-only output; detected-but-undecodable audio fails explicitly rather than being silently discarded. Process budgets are thirty seconds per probe and ninety seconds aggregate, subject to native-call limitations. No ffprobe dependency or persistent fixtures are introduced.

After discussing a third-party YouTube guide, Andreas retained existing CRF/QP and speed settings and limited changes to H.264 High Profile. CPU options and active NVIDIA/AMD/Intel conversion-profile/probe options now explicitly include -profile:v high only for H.264. Existing MP4 +faststart and HEVC-only hvc1 were already present and are preserved. No codec level, frame-rate, resolution, audio-format/bitrate, HEVC/AV1 profile, recording, or prerequisite change was introduced.

### Validation

Automatic BWDIF checkpoint passed 480 tests, including six controlled tests for exact priority/early stop, failure evidence, Mixed/TFF and detected BFF handling, unchanged progressive/telecine/inconclusive sources, cancellation, bounded all-route failure, and field-order arguments. Expanded actual dropdown interaction and generated queue tests exercise automatic selection at both doubled-rate examples, audio/timing/progressive geometry/SAR, Repair/vid.stab, original/occupied-output preservation, and owned cleanup.

Audio selection checkpoint passed 488 tests. Eight new tests cover the reported DTS-first/MP1-later pattern using controlled decode outcomes, first-decodable ordering, complete/no-audio and malformed/duplicate/oversized listings, all-candidate failure without sound loss, cancellation, Remove sound bypass, command/input identity and mapping-only adaptation, environment/directory preservation, and nonempty decoded-frame evidence. Existing real media queues remain passing. The original MPEG file itself was not independently processed here.

Final H.264 checkpoint passed 490 tests. Two new regressions verify exactly one High Profile request for H.264 CPU/all GPU conversion and active GPU probes, no H.264-only profile leakage into HEVC/AV1, preserved faststart/hvc1/audio/output arguments, and no forced codec level or frame rate. Authoritative rereads confirmed the CPU and GPU profile insertions and Cargo version.

### Remaining work

Retry the original MPEG clip on disposable input/output locations and inspect selected audio stream, playback, duration, and synchronization. Native BWDIF fallback and representative restoration/deinterlacing quality/performance remain T15/T21 review; AMD hardware is not available for Andreas to test. Do not claim QSV/Intel Vulkan fixed or exhaustive GPU acceptance. File-size and lightweight temporal-consistency scoring for field order were discussed only and are not implemented. Preserve the MiniGit persistence/report-route warning, counters/subtrees, and supplied empty Done section.

## 2026-11-10: T21 Conservative Mixed handling and native audio review

### Outcome

Andreas withdrew the automatic Mixed-to-TFF policy after inspecting the Canon MTS material. Removed that assumption from Auto BWDIF while preserving explicit overrides and backend priority. The Mixed-policy build compiled with zero errors/warnings; the final complete suite passed 491 tests, zero failed, ignored, measured, filtered out, or warnings.

Andreas reported the original MPEG conversion worked on v0.1.80. The submitted completion log confirms rejection of DTS stream #0:0, selection of MP1 stream #0:2, NVIDIA H.264 High output, mono Opus at 48 kHz/64 kb/s, faststart, 1608 output frames, and progressive pass-through. This resolves the requested native conversion retry; detailed independent playback/synchronization measurements were not supplied.

### Changes

Auto BWDIF now processes only SourceKind::Interlaced with its detected TFF/BFF order. Mixed, progressive, possible-telecine, and inconclusive results remain unchanged and do not start deinterlacer probes. Explicit BWDIF Auto TFF and other manual TFF/BFF choices remain user overrides. Updated hover guidance accordingly. NVIDIA Vulkan, AMD Vulkan, Intel Vulkan, then CPU BWDIF readiness-probe fallback is unchanged.

### Validation

Updated field-order tests retain both detected orders through fallback, include Mixed in no-probe/unchanged-arguments coverage, and keep cancellation/all-failure tests on confirmed interlaced input. Added a regression proving Mixed still honors an explicit TFF override without claiming reclassification. Authoritative source confirms the automatic Mixed branch is removed. All 491 tests passed without warnings; no production change followed the successful build/test checkpoint.

### Remaining work

A separate v0.1.80 Letterman-sample log exposes an unresolved Opus encoding-layout failure: selected AC-3 stream #0:1 decodes, but libopus rejects 5.1(side) with mapping family -1 across NVIDIA, Intel, and CPU video attempts. Current audio preparation validates decoding only and therefore misses output-encoder compatibility. No surround fix has been applied. The next implementation should investigate explicit six-channel layout/order compatibility and Opus encode readiness without silently downmixing, dropping sound, changing codec/bitrate, or installing prerequisites. Do not claim that mapping_family=1 alone fixes an unsupported layout; verify actual encoding.

The same clip has two TFF windows and an inconclusive third window, producing Inconclusive overall. That detector result is separate from the audio failure; no detector/frame-rate change is authorized by this log. File-size/motion-continuity scoring remains discussion only. Current authoritative backlog contains T21 but no T15 row; the intervening removal was not observed, so preserve the supplied structure/counters and do not reconstruct IDs or attribute a new cause. Retain the existing MiniGit persistence/report-route warning.

## 2026-11-10: T21 Six-channel Opus compatibility and encoding readiness

### Outcome

Implemented and verified an explicit six-channel mapping for decoded 5.1(side) audio. Compile check and the separate deployable build passed with zero errors/warnings. The final complete suite passed 494 tests, zero failed, ignored, measured, filtered out, or warnings. The original Letterman sample has not yet been retried; generated-media verification is not native acceptance.

### Changes

src/conversion_audio.rs now validates actual bounded libopus encoding after candidate decoding, before retaining a selected track. The encode check uses the existing 64k bitrate and shares the original thirty-second per-process/ninety-second aggregate preparation budgets, cancellation, containment, and bounded diagnostics. Candidates that fail encoding are rejected explicitly; detected audio is never silently discarded when all candidates fail.

Consistent decoded six-channel 5.1(side) evidence enables a pure pan mapping into 5.1: FL/FR/FC/LFE remain unchanged, SL maps to BL, and SR maps to BR. Explicit six-channel output and Opus mapping family 1 accompany that mapping. No channels are mixed or discarded. The same immutable mapping is reused for every video-encoder attempt, with executable/input identity and conflicting-option checks. Other layouts receive the encoding readiness check without this surround remap.

Codec, bitrate, selected video encoder, video filters, frame-rate/detection policy, recording, original preservation, occupied-output safety, external FFmpeg, and embedded NNEDI boundaries remain unchanged. No prerequisites, drivers, or security settings changed.

### Validation

Three added tests cover consistent decoded layout evidence, exact one-to-one surround mapping/options across CPU/NVIDIA/AMD/Intel video-encoder commands and conflict rejection, and actual generated AC-3 5.1(side) preparation/Opus encoding/full decoding. The media test exercises short and longer generated tracks, confirms six decoded output channels, preserves source/unrelated files, and verifies owned temporary cleanup. Existing generated-media, cancellation, no-audio/Remove sound, stream-selection, deinterlacing/stabilization, recording, output-safety, and portable tests remain passing. Targeted authoritative rereads verified production integration after application.

### Remaining work

Retry the Letterman sample with sound enabled and other settings unchanged. Confirm successful completion, logged six-channel mapping, retained selected encoder, playback, channel behavior, and synchronization. Its Inconclusive video classification is separate and unchanged. The successful old-MPEG retry remains resolved. T21 stays open for native review; QSV/Intel Vulkan operation and unavailable AMD testing remain separate. Preserve the MiniGit backlog persistence/report-route warning and supplied backlog structure.

## 2026-11-10: T21 Automatic frame-selective BWDIF and removal of embedded NNEDI

### Outcome

Andreas reported that the Letterman surround-audio conversion worked. This accepts his reported conversion success; no independent detailed channel-placement or synchronization measurement is inferred.

Andreas approved automatic BWDIF, removal of the visible Deinterlace selector/label, and removal of NNEDI from the binary because it was too slow. He subsequently approved processing confirmed interlaced frames rather than skipping a whole clip because some evidence is undetermined.

Current authoritative Cargo version is 0.1.85. The deployable build passed with zero errors/warnings. The final complete suite passed 484 tests, zero failed, ignored, measured, filtered out, or warnings. No production change followed that build/test checkpoint.

### Changes

src/source_preparation.rs replaces the compiled NNEDI module and retains immutable processing proof across encoder attempts. src/lib.rs no longer includes the NNEDI module, and build.rs no longer tracks nnedi3_weights.bin. NNEDI implementation, extraction, embedded weights, and their obsolete compiled tests are disconnected from the build. The user's supplied root weights and retired source files were not deleted. The Repair heading and three remaining repair controls stay visible; the Deinterlace selector and label are removed. Internal fixed-route fixtures remain for regression coverage, not as visible manual controls.

The default route now inspects bounded sample evidence and permits frame-selective processing when interlaced content evidence exists, including the reported Letterman combination of two TFF windows and an inconclusive third. The original sample classifier is unchanged; this is not a reclassification of the entire clip as TFF. Potential telecine and sources without interlaced content evidence retain conservative pass-through.

src/frame_deinterlace.rs runs idet over the decoded stream. Only agreeing single/multiple TFF or BFF decisions with neither repeated-field indication select the corresponding BWDIF output. Progressive, undetermined, conflicting, and repeated-field frames retain their pixels/timestamps through this deinterlacing stage. Each original frame is retained once or replaced by its two deinterlaced fields. Subsequent enabled Repair/resizing still applies normally.

Both parity candidates are computed. Six lanes keep producing frames before timestamp interleaving; final metadata selection occurs afterward, preventing a sparse branch from withholding all output until EOF. This is not a claim that bypassed frames incur no candidate-processing cost. Output intervals may vary; no uniform doubled rate, ETA, subjective quality, or performance improvement is promised.

Readiness probes try NVIDIA Vulkan, AMD Vulkan, Intel Vulkan, then CPU BWDIF, validating actual selective processing of generated tags covering both field orders. Cancellation does not advance the chain. The selected route is retained through encoder attempts and both stabilization passes. Codec/encoder choice remains independent. Existing audio/bitrate, output safety, originals, no-overwrite behavior, recording, and prerequisite/security boundaries remain.

Long final-filter diagnostics now preserve both the beginning and end within the existing 4096-byte line limit, explicitly marking the omitted middle. This retains deinterlacing plus final stabilization/resizing evidence without enlarging retained-output limits.

### Validation

The earlier automatic-only checkpoint passed 476 tests. Four added selective-path tests then passed in isolation with the complete 480-test suite: exhaustive routing of all 48 detector combinations, selection-after-interleaving structure, actual CPU output count/timestamps and unchanged-frame checksums, and live output before EOF with cancellation.

Integration adds the reported Letterman counts as a controlled regression, candidate cancellation/proof checks, and actual generated queue verification at both field orders and rate examples with audio, Repair/vid.stab, SAR, full decoding, original/occupied-output preservation, and owned cleanup. Expected selective frame counts come from complete per-frame idet evidence rather than weakening assertions to accept arbitrary counts. Existing progressive/ambiguous-source, fixed CPU BWDIF, surround-audio, encoder snapshot/fallback, recording, layout, and portable regressions pass.

A remaining old progress-label expectation was corrected test-only. The first integrated selective suite exposed diagnostic truncation hiding the final vidstab filter, not a failed conversion. The bounded head/tail diagnostic correction and its added regression passed the final 484-test suite. Targeted authoritative rereads confirmed the production routing, selective graph composition, logger, and Cargo version.

### Remaining work

Native Letterman HEVC/NVIDIA retry on 0.1.85 remains ready but unreported. Check selected route/encoder, moving-edge detail, uncertain sections, playback, duration, synchronization, and whole-job performance with other settings fixed. The earlier user log already established successful HEVC encoding without deinterlacing; it did not establish this new selective HEVC path.

An earlier generated libx264 integration trace reported an implausibly high MB rate and automatic level 6.2 with the interleaver's microsecond timebase, while frame counts, timestamps, and duration were correct. Selected-encoder rate/level metadata and native compatibility remain review items; do not claim that concern resolved or force a uniform frame rate as an unverified shortcut.

T21 remains open for substantive native review. Preserve the MiniGit persistence/report-route warning, supplied counters and empty Done section. Do not reconstruct removed IDs, reintroduce NNEDI from historical child context, reinstall prerequisites, or repeat unchanged builds/tests for documentation updates.

## 2026-11-10: T21 Native selective-deinterlacing acceptance and completion

### Outcome

Andreas reported that all tested samples seem to work and supplied four completed Converter 0.1.85 HEVC/NVIDIA logs. This satisfies the representative native review for T21 on his tested setup. T21 is complete, its completed To test protocol is cleared, and its complete existing subtree is moved to Done without reconstructing other IDs or using the affected backlog serialization route.

No implementation, build, or test remains pending for this work. The last deployable build and complete 484-test suite passed without errors/warnings; no source changed afterward. These acceptance/documentation updates require no rebuild or unchanged test rerun.

### Changes

Recorded user acceptance in the current project definition and task verification. Preserved task/child counters, historical completed children, the no-T15 structure, source assets, and the MiniGit persistence/report-route warning. Cleared the Session handoff because the selected implementation and representative review are finished; the handoff is not a status archive.

### Validation

Letterman Job 4 retained NVIDIA bwdif_vulkan and hevc_nvenc, completed 1920x1080 progressive-marked HEVC/hvc1 output with six-channel Opus at the unchanged 64 kb/s, and reported 3295 output frames. Its full-stream idet summary has 1780 input frames: 1515 single-frame TFF decisions, one progressive, and 264 undetermined; all multiple-frame decisions are TFF and repeated-field indications are neither. Thus 1515 doubled frames plus 265 retained originals equals the reported 3295 outputs exactly. The 2.22x/26.70-second figures describe the reported encoding pass, not independently measured whole-job time. The pre-existing input H.264 decode warning remains visible; successful completion does not establish a repaired or wholly undamaged source.

Canon MTS Job 5 also retained NVIDIA Vulkan BWDIF and NVIDIA HEVC, preserved 1440x1080/SAR 4:3, and produced 157 frames over the reported 6.24 seconds from 156 inspected input frames. This is consistent with one qualifying frame contributing its additional field, rather than blanket-doubling the mostly progressive clip. Audio remained stereo Opus.

AVI Job 6 was classified progressive and retained 34 output frames without a deinterlace filter. MPEG Job 7 was progressive and retained 1608 frames without a deinterlace filter; it rejected the bad DTS stream and selected MP1 stream #0:2 for mono Opus. All four logs report completed NVIDIA HEVC conversion, and Andreas reports the samples work.

Acceptance is scoped to these representative inputs and Andreas's machine. It is not exhaustive GPU/codec/cadence coverage or an independent detailed synchronization, channel-placement, or bitstream-level measurement. The earlier generated CPU libx264 MB-rate/automatic-level warning is not resolved by successful NVIDIA HEVC operation; preserve it as a codec-specific compatibility caveat, not a new mandatory acceptance gate without a concrete failure or further request.

## 2026-11-10: T26 Multichannel passthrough or channel-scaled Opus VBR

### Outcome

Implemented the agreed multichannel policy in Converter 0.1.87. Copy selected MP4-compatible audio confirmed at or below 500000 bit/s; otherwise encode Opus with explicit VBR at 64000 bit/s times the decoded channel count. Andreas additionally approved conversion when source bitrate is unknown, if possible. Mono/stereo retains its existing profile.

### Changes

Added src/conversion_audio_policy.rs for consistent decoded channel/layout evidence, selected-stream bitrate bounds, inclusive copy eligibility, and typed output modes. Audio preparation validates bounded MP4 copy readiness or the actual Opus profile and freezes that mode through all video-encoder attempts. Copy uses no audio filter or encoding bitrate; conversion preserves channels and the established pure six-channel surround mapping. Eight channels target 512000 bit/s without a 500000 clamp. Unknown, conflicting, or boundary-ambiguous bitrate evidence converts rather than authorizing an unproven copy.

Readiness remains cancellable and within the existing thirty-second process/ninety-second aggregate budgets. MP4 copy probes write only to a bounded pipe with deferred fragmented metadata; normal output retains MP4 faststart and existing reservation/finalization safety. No recording, video-profile, deinterlacing, prerequisite, driver, or security changes were introduced.

Andreas instructed treating the historical missing backlog entries as his intentional edits/removals. Superseded the old mutation-route precaution in PROJECT.md without claiming an engine investigation or fix, and did not reconstruct removed tasks. Updated user-facing audio guidance.

### Validation

The deployable 0.1.87 build passed without errors/warnings. The final complete suite passed 493 tests, zero failed, ignored, measured, filtered out, or warnings. No production change followed that successful build; the final packet-hash parser correction was test-only.

Generated fixtures verify real six-channel 448k AC-3 copy into MP4 with identical compressed packet-payload SHA-256 sequences, full decoding/layout, short tracks, occupied-output and original/unrelated-file preservation; unknown-bitrate eight-channel Opus with a 512000-bit/s VBR target; incompatible-copy WavPack conversion without downmixing; and higher-bitrate six-channel Opus mapping. Pure tests verify threshold boundaries, stream-local and ambiguous metadata, channel-scaled targets, consistent layouts, conflicts, immutable arguments across all twelve codec/backend encoders, and cancellation/budget checks. The existing full queue, filter, fallback, recording, portable, and cleanup regressions also passed.

Initial validation found premature AC-3 MP4 probe metadata; delay_moov corrected readiness. A subsequent payload-equality failure came from comparing the final framehash side-data column rather than the sixth payload-hash column. The test-only correction preserves exact compressed-payload and packet-count assertions. These fixtures do not constitute exhaustive native playback, synchronization, speaker-placement, or player/hardware acceptance.

## 2026-11-10: T27, T27.1, T27.2, T27.3 Standalone Recorder split

### Outcome

Recorder 0.1.88 is an independent recording-only application with its own Cargo/executable identity, direct recording interface, FFmpeg staging namespace, and portable package. All project mutations targeted Recorder; no Converter project changes were issued. The standalone deployable build passed without errors/warnings and the final complete suite passed 188 tests without failures or warnings.

### Changes

Replaced the combined application shell with RecorderApp, retaining full-monitor/selected-area/window controls, local requested previews, audio input and No sound, FPS/pointer settings, asynchronous folder selection, recording-specific GPU proof, elapsed/status/diagnostics, graceful Stop, and saved-resize acknowledgement. Removed conversion navigation, file-drop admission, batch/watchfolder work, conversion codec/quality controls, Repair, stabilization, deinterlacing, and conversion-audio selection.

Extracted the recording dependencies formerly hosted by conversion modules into src/media.rs, src/recording_streams.rs, and src/folder_picker.rs. Retained progress semantics, unchanged even-canvas padding, bounded independent pipe draining, output reservation/no-replace finalization, process containment, audio/resource identity, real-time encoder profiles, and failure/cancellation cleanup. Reduced src/gpu.rs to adapter/encoder proof used by recording. Removed disconnected conversion-only source/tests, retired NNEDI source, and the conversion encoding reference. Retained the existing icon and dependencies needed by recording and explicit FFmpeg download; no shared cross-project crate was introduced.

Renamed Cargo package, window, downloader branding, owned temporary namespaces, portable executable/folder/manifest, and confined packaging-test override for Recorder. Explicit portable preparation stages Recorder.exe and documentation, not FFmpeg. Portable fixture cleanup now surfaces failure. Replaced inherited snapshot-heavy project/usage/acceptance guidance with concise recording-only documentation, preserved append-only inherited history as provenance and existing backlog counters/records, and retained Recorder's MiniGit project configuration.

### Validation

The native Recorder 0.1.88 deployable build completed with zero errors/warnings. Final complete suite: 188 passed, zero failed, ignored, measured, filtered out, or warnings. No production change followed the successful build; final corrections affected tests only.

Generated-media tests passed actual recording and complete video/audio decoding without desktop or microphone capture, including the 120-FPS timing regression, graceful Stop, and recording GPU readiness. Existing controlled coverage passed immutable audio/encoder/FPS requests, target identity/geometry, resize acknowledgement, failure/no silent live restart, cancellation, process/pipe cleanup, occupied/racing outputs, and owned temporary cleanup. New split coverage verifies independent package/module identity, recording-only headless UI, ignored dropped videos, deferred folders, minimum size, FFmpeg header without discovery/capture, bounded extracted readers/progress, and independent asynchronous folder selection.

The real built-release portable smoke passed for thin-release/recorder.exe, matching Recorder.exe/document bytes and manifest identity, absence of bundled FFmpeg, and removal of its exclusively owned temporary package fixture. It did not create a persistent dist release. Authoritative source rereads confirmed the compiled recording-only module graph, application/admission changes, extracted helpers, selected recording GPU command, Cargo identity, and final generated-recording fixture.

Initial media-test failures reported missing project-root FFmpeg; Andreas supplied the trusted executable rather than authorizing an automatic download. A subsequent generated-video smoke timed out in its separate ten-second version probe. That test now uses the existing normal bounded executable validation, retaining generated capture replacement, Stop, full decoding, frame/time consistency, output-safety, and cleanup assertions. Production deadlines and security settings were not altered. Additional test-only header coverage uses the retained verified-service fixture and removes its unused-helper warning without starting discovery or capture.

### Remaining work

No implementation, build, or automated verification remains pending for the split. Representative standalone native appearance, relocated launch, physical capture/audio, playback/synchronization, and performance have not been independently reported; the optional concise review is in ACCEPTANCE.md. These limits do not reopen accepted inherited workflows or authorize changes to Converter, drivers, prerequisites, security, or the retained icon.