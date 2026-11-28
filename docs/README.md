# Recorder

Recorder is a compact Windows screen recorder with full-screen, window, and selected-area capture, audio-input selection, automatic or manual frame rate, mouse-pointer control, and validated GPU encoding. It saves local MP4 recordings without replacing existing files.

## Setup

Run Recorder.exe with a trusted ffmpeg.exe beside it, use Browse to choose an external executable, or explicitly click Download to install and validate the supported FFmpeg build beside Recorder. FFmpeg is not bundled, and downloads never start automatically. Wait for FOUND before recording. FFmpeg details shows the verified path and version; Recheck refreshes discovery.

Keep any reported download recovery files. Do not disable security controls or install drivers as a workaround for a failed check.

## Record

Choose Full screen, Area, or Window. Select a monitor, explicitly use Set record area for an area preview, or select one application window. Refresh targets if the selection is no longer available.

Choose Default recording device, a listed audio input, or No sound. The default is the Windows recording input, not computer playback sound. Loopback and combined microphone/computer audio are not offered.

Auto frame rate uses the selected target's known monitor refresh rate. Manual choices include 24, 25, 30, 50, 60, and 120 FPS. Show mouse pointer starts enabled. Use GPU for recording selects a currently validated recording profile when available; otherwise CPU is selected before capture. A failed live recording is not silently restarted.

Choose an existing output folder, or leave the default: Recordings beside Recorder. The default folder is created only when an admitted recording starts, not when opening the application or cancelling Browse.

Press Record, then Stop to finalize the MP4. Elapsed time, status, saved path, and recording diagnostics remain available. Closing, minimizing, resizing, or otherwise invalidating the selected window can stop capture; a saved resize-stop recording shows an OK acknowledgement.

## Output

Names follow Recording-[WindowName-]YYYY-MM-DD-HHMMSS.mp4, with suffixes for occupied names. Recording uses H.264 and, when enabled, AAC audio at 128 kb/s/48 kHz. CPU uses libx264 fast/CRF 23; NVIDIA, AMD, and Intel have separate validated real-time profiles.

Recorder has no video conversion, dropped-file queue, batch/watchfolder, Repair, or deinterlacing controls. Converter remains a separate application.

## Portable use and verification

Explicit portable preparation creates a Recorder-v<version> folder containing Recorder.exe, this README, ACCEPTANCE.md, and MANIFEST.txt. Supply FFmpeg separately or select it with Browse. Packaging never downloads or bundles it.

Media processing and area previews stay local. Automated tests use generated media rather than physical screen/audio capture. See ACCEPTANCE.md for evidence boundaries and the standalone native checks still pending.