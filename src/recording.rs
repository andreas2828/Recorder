use std::ffi::OsString;

#[cfg(all(test, windows))]
#[path = "recording_tests.rs"]
mod tests;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::capture::CaptureTarget;
use crate::media::{is_internal_temporary, ProgressSnapshot, EVEN_CANVAS_FILTER};
use crate::ffmpeg::VerifiedFfmpeg;
use crate::gpu::GpuBrand;
use crate::recording_streams::{finish_reader, start_reader, Capture};
use crate::output::TemporaryOutput;
use crate::platform::ContainedChild;
use crate::recording_names::{local_stamp, recording_basename};
use crate::settings::{RecordingAudio, RecordingFrameRate, RecordingSettings};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RecordingPhase {
    #[default]
    Idle,
    Preparing,
    Recording,
    Stopping,
    Completed,
    Cancelled,
    Failed,
}

impl RecordingPhase {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Preparing | Self::Recording | Self::Stopping)
    }
}

#[derive(Clone, Debug, Default)]
pub struct RecordingView {
    pub phase: RecordingPhase,
    pub detail: String,
    pub output: Option<PathBuf>,
    pub elapsed: Duration,
    pub progress: ProgressSnapshot,
    pub diagnostics: String,
    pub backend: Option<GpuBrand>,
    pub stop_reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct RecordingRequest {
    pub ffmpeg: VerifiedFfmpeg,
    pub target: CaptureTarget,
    pub settings: RecordingSettings,
    pub fps: u32,
    pub lock_monitor_rate: bool,
    pub audio: crate::audio::AudioPlan,
    gpu_proof: Option<crate::recording_gpu::RecordingGpuReport>,
    pub backend: Option<GpuBrand>,
}

impl RecordingRequest {
    pub fn resolve_frame_rate(target: &CaptureTarget, settings: &RecordingSettings) -> Result<(u32, bool), String> {
        let lock_monitor_rate = settings.frame_rate == RecordingFrameRate::Auto;
        let fps = match settings.frame_rate {
            RecordingFrameRate::Auto => target.refresh_rate()
                .ok_or_else(|| "Monitor refresh rate is unavailable; select a manual frame rate".to_owned())?,
            RecordingFrameRate::Fixed(fps) => u32::from(fps),
        };
        target.gdigrab_arguments(fps, settings.show_mouse_pointer)?;
        Ok((fps, lock_monitor_rate))
    }

    pub fn from_settings(ffmpeg: VerifiedFfmpeg, target: CaptureTarget,
        settings: RecordingSettings) -> Result<Self, String> {
        Self::from_resources(ffmpeg, target, settings, None, None)
    }

    pub fn from_resources(ffmpeg: VerifiedFfmpeg, target: CaptureTarget,
        settings: RecordingSettings, audio_report: Option<&crate::audio::AudioReport>,
        gpu_report: Option<&crate::recording_gpu::RecordingGpuReport>) -> Result<Self, String> {
        if !ffmpeg.path.is_absolute() {
            return Err("Validate FFmpeg before recording".to_owned());
        }
        if settings.output_folder.as_ref().is_some_and(|folder| !folder.is_absolute()) {
            return Err("Choose an absolute recording output folder".to_owned());
        }
        let audio = if settings.audio == RecordingAudio::NoSound {
            crate::audio::AudioPlan::NoSound
        } else {
            let report = audio_report.filter(|report| report.executable == ffmpeg)
                .ok_or("Audio inputs are not validated for this FFmpeg; recheck inputs or select No sound")?;
            match settings.audio {
                RecordingAudio::DefaultRecordingDevice => report.default_plan()?,
                RecordingAudio::Device => report.device_plan(
                    settings.audio_device_id.as_deref().ok_or("Choose a listed audio input")?
                )?,
                RecordingAudio::NoSound => unreachable!(),
            }
        };
        let (fps, lock_monitor_rate) = Self::resolve_frame_rate(&target, &settings)?;
        let backend = gpu_report.filter(|_| settings.use_gpu)
            .and_then(|report| report.backend_for(&ffmpeg, fps));
        let gpu_proof = gpu_report.filter(|_| backend.is_some()).cloned();
        let request = Self { ffmpeg, target, settings, fps, lock_monitor_rate, backend, audio, gpu_proof };
        request.validate_resources()?;
        Ok(request)
    }

    fn validate_resources(&self) -> Result<(), String> {
        match (&self.audio, self.settings.audio) {
            (crate::audio::AudioPlan::NoSound, RecordingAudio::NoSound) => {}
            (crate::audio::AudioPlan::DirectShow { id, .. }, RecordingAudio::Device)
                if self.settings.audio_device_id.as_deref() == Some(id.as_str()) => {}
            (crate::audio::AudioPlan::DirectShow { .. }, RecordingAudio::DefaultRecordingDevice) => {}
            _ => return Err("Recording audio selection does not match its resolved snapshot".to_owned()),
        }
        self.audio.ffmpeg_input()?;
        if let Some(backend) = self.backend {
            if !self.settings.use_gpu || self.gpu_proof.as_ref()
                .and_then(|report| report.backend_for(&self.ffmpeg, self.fps)) != Some(backend) {
                return Err("Recording GPU lacks matching executable/frame-rate profile validation".to_owned());
            }
        }
        Ok(())
    }
}

fn backend_label(backend: Option<GpuBrand>) -> String {
    backend.map(|brand| format!("GPU - {}", brand.label()))
        .unwrap_or_else(|| "CPU - libx264 fast".to_owned())
}

pub fn recording_arguments(request: &RecordingRequest, temporary: &Path) -> Result<Vec<OsString>, String> {
    request.validate_resources()?;
    if !temporary.is_absolute() || !is_internal_temporary(temporary)
        || temporary.extension().is_none_or(|extension| !extension.eq_ignore_ascii_case("mp4")) {
        return Err("Recording requires an exclusively reserved application temporary MP4".to_owned());
    }
    let mut arguments: Vec<OsString> = [
        "-hide_banner", "-nostats", "-loglevel", "info", "-progress", "pipe:1", "-y",
    ].into_iter().map(OsString::from).collect();
    arguments.extend(request.target.gdigrab_arguments(request.fps, request.settings.show_mouse_pointer)?);
    if let Some(input) = request.audio.ffmpeg_input()? {
        arguments.extend(["-f", "dshow", "-i"].into_iter().map(OsString::from));
        arguments.push(input);
        arguments.extend(["-map", "0:v:0", "-map", "1:a:0", "-c:a", "aac",
            "-b:a", "128k", "-ar", "48000"].into_iter().map(OsString::from));
    } else {
        arguments.extend(["-map", "0:v:0", "-an"].into_iter().map(OsString::from));
    }
    arguments.extend(crate::recording_gpu::video_arguments(request.backend));
    // This is an output option, after every input, using the immutable capture rate.
    arguments.extend([OsString::from("-r"), request.fps.to_string().into()]);
    arguments.push("-vf".into());
    arguments.push(EVEN_CANVAS_FILTER.into());
    arguments.extend(["-movflags", "+faststart", "-f", "mp4"].into_iter().map(OsString::from));
    arguments.push(temporary.as_os_str().to_owned());
    Ok(arguments)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
struct SharedRecording {
    view: RecordingView,
    started: Option<Instant>,
}

type CommandFactory = Arc < dyn Fn(&RecordingRequest, &Path, &Path) -> Result<Command, String> + Send + Sync >;
type TargetValidator = Arc < dyn Fn(&CaptureTarget, bool) -> Result<(), String> + Send + Sync >;

pub struct RecordingService {
    shared: Arc<Mutex<SharedRecording>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    factory: CommandFactory,
    validator: TargetValidator,
    stop_timeout: Duration,
    validation_interval: Duration,
}

impl Default for RecordingService {
    fn default() -> Self {
        Self {
            shared: Arc::new(Mutex::new(SharedRecording::default())),
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
            factory: Arc::new(|request, temporary, _| {
                let mut command = Command::new(&request.ffmpeg.path);
                command.args(recording_arguments(request, temporary)?);
                Ok(command)
            }),
            validator: Arc::new(CaptureTarget::validate_live),
            stop_timeout: Duration::from_secs(10),
            validation_interval: Duration::from_millis(500),
        }
    }
}

impl RecordingService {
    pub fn view(&self) -> RecordingView {
        let state = lock(&self.shared);
        let mut view = state.view.clone();
        if view.phase.is_active() {
            if let Some(started) = state.started {
                view.elapsed = started.elapsed();
            }
        }
        view
    }

    #[cfg(test)]
    pub(crate) fn test_active() -> Self {
        let service = Self::default();
        lock(&service.shared).view.phase = RecordingPhase::Preparing;
        service
    }

    pub fn is_active(&self) -> bool {
        lock(&self.shared).view.phase.is_active()
    }

    /// Admission is lexical only. Target validation, directory I/O, naming, and
    /// encoder ownership remain on the background worker.
    pub fn start(&mut self, request: RecordingRequest) -> Result<(), String> {
        if self.is_active() || self.worker.as_ref().is_some_and(|worker| !worker.is_finished()) {
            return Err("A recording is already active or finishing".to_owned());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        if !request.ffmpeg.path.is_absolute() {
            return Err("Recording requires a verified absolute FFmpeg path".to_owned());
        }
        if request.settings.output_folder.as_ref().is_some_and(|folder| !folder.is_absolute()) {
            return Err("Recording output folder must be absolute".to_owned());
        }
        request.validate_resources()?;
        request.target.bounds().validate()?;
        if !(1..=1000).contains(&request.fps) {
            return Err("Recording frame rate must be between 1 and 1000 FPS".to_owned());
        }
        self.stop = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&self.stop);
        let shared = Arc::clone(&self.shared);
        let factory = Arc::clone(&self.factory);
        let validator = Arc::clone(&self.validator);
        let stop_timeout = self.stop_timeout;
        let validation_interval = self.validation_interval;
        {
            let mut state = lock(&self.shared);
            state.view = RecordingView {
                phase: RecordingPhase::Preparing,
                detail: "Preparing recording".to_owned(),
                backend: request.backend,
                ..RecordingView::default()
            };
            state.started = None;
        }
        let worker = thread::Builder::new().name("screen-recording".to_owned()).spawn(move || {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_recording(&request, &shared, &stop, &factory, &validator,
                    stop_timeout, validation_interval)
            })).unwrap_or_else(|_| Err("Recording worker stopped unexpectedly".to_owned()));
            let mut state = lock(&shared);
            if let Some(started) = state.started.take() {
                state.view.elapsed = started.elapsed();
            }
            match outcome {
                Ok(Outcome::Completed { output, reason }) => {
                    state.view.phase = RecordingPhase::Completed;
                    state.view.output = Some(output);
                    state.view.detail = if reason.is_some() {
                        "Saved recording; capture stopped because its target changed".to_owned()
                    } else {
                        format!("Saved recording using {} - audio: {}",
                            backend_label(request.backend), request.audio.label())
                    };
                    state.view.stop_reason = reason;
                }
                Ok(Outcome::Cancelled) => {
                    state.view.phase = RecordingPhase::Cancelled;
                    state.view.detail = "Recording cancelled before capture; no completed output".to_owned();
                }
                Err(error) => {
                    state.view.phase = RecordingPhase::Failed;
                    state.view.output = None;
                    state.view.detail = error.chars().take(4096).collect();
                }
            }
        });
        match worker {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => {
                let error = format!("Cannot start recording worker: {error}");
                let mut state = lock(&self.shared);
                state.view.phase = RecordingPhase::Failed;
                state.view.detail = error.clone();
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn shutdown(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for RecordingService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

enum Outcome {
    Completed { output: PathBuf, reason: Option<String> },
    Cancelled,
}

fn update_capture(shared: &Mutex<SharedRecording>, capture: &Mutex<Capture>) {
    let (progress, diagnostics) = lock(capture).snapshot();
    let mut state = lock(shared);
    state.view.progress = progress;
    state.view.diagnostics = diagnostics;
}

fn prepare_recording_output_folder(
    selected: Option<&Path>,
    executable: impl FnOnce() -> std::io::Result<std::path::PathBuf>,
) -> Result<std::path::PathBuf, String> {
    let folder = if let Some(selected) = selected {
        if !selected.is_absolute() {
            return Err("Recording output folder must be absolute".to_owned());
        }
        selected.to_owned()
    } else {
        let executable = executable()
            .map_err(|error| format!("Cannot locate Recorder for default recordings: {error}"))?;
        let parent = executable.parent().filter(|parent| parent.is_absolute())
            .ok_or("Cannot locate Recorder's executable directory for recordings")?;
        let folder = parent.join("Recordings");
        match std::fs::create_dir(&folder) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!(
                "Cannot create default recording folder {}: {error}", folder.display(),
            )),
        }
        folder
    };
    let folder = folder.canonicalize()
        .map_err(|error| format!("Cannot access recording folder: {error}"))?;
    if !folder.is_dir() {
        return Err("Recording output location is not a folder".to_owned());
    }
    Ok(folder)
}

fn run_recording(
    request: &RecordingRequest,
    shared: &Mutex<SharedRecording>,
    stop: &AtomicBool,
    factory: &CommandFactory,
    validator: &TargetValidator,
    stop_timeout: Duration,
    validation_interval: Duration,
) -> Result<Outcome, String> {
    if stop.load(Ordering::SeqCst) { return Ok(Outcome::Cancelled); }
    validator(&request.target, request.lock_monitor_rate)?;
    if stop.load(Ordering::SeqCst) { return Ok(Outcome::Cancelled); }
    let folder = prepare_recording_output_folder(
        request.settings.output_folder.as_deref(), std::env::current_exe,
    )?;
    if stop.load(Ordering::SeqCst) { return Ok(Outcome::Cancelled); }
    let destination = folder.join(recording_basename(request.target.window_name(), local_stamp()?)?);
    let temporary = TemporaryOutput::reserve_unique(&destination)?;
    let mut command = factory(request, temporary.temporary_path(), temporary.destination())?;
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if stop.load(Ordering::SeqCst) { return Ok(Outcome::Cancelled); }
    let mut process = ContainedChild::spawn(command)
        .map_err(|error| format!("Cannot start contained recording: {error}"))?;
    let mut input = process.child.stdin.take();
    let stdout = process.child.stdout.take().ok_or("Recording stdout pipe is missing")?;
    let stderr = process.child.stderr.take().ok_or("Recording stderr pipe is missing")?;
    let capture = Arc::new(Mutex::new(Capture::default()));
    let stdout = start_reader(stdout, Arc::clone(&capture), false)?;
    let stderr = start_reader(stderr, Arc::clone(&capture), true)?;
    {
        let mut state = lock(shared);
        state.started = Some(Instant::now());
        state.view.phase = RecordingPhase::Recording;
        state.view.backend = request.backend;
        state.view.detail = format!("Recording using {} - audio: {}",
            backend_label(request.backend), request.audio.label());
    }
    let mut stopping: Option<Instant> = None;
    let mut reason: Option<String> = None;
    let mut last_validation = Instant::now();
    let status = loop {
        if let Some(status) = process.child.try_wait()
            .map_err(|error| format!("Cannot monitor recording: {error}"))?
        {
            break status;
        }
        if stopping.is_none() && last_validation.elapsed() >= validation_interval {
            last_validation = Instant::now();
            if let Err(error) = validator(&request.target, request.lock_monitor_rate) {
                reason = Some(error.chars().take(2048).collect());
            }
        }
        if stopping.is_none() && (stop.load(Ordering::SeqCst) || reason.is_some()) {
            stopping = Some(Instant::now());
            {
                let mut state = lock(shared);
                state.view.phase = RecordingPhase::Stopping;
                state.view.detail = "Stopping recording and finalizing MP4".to_owned();
            }
            // FFmpeg's own quit protocol permits trailer/faststart completion.
            // Close stdin afterward. A broken pipe may simply mean it just exited.
            if let Some(mut input) = input.take() {
                let _ = input.write_all(b"q\n").and_then(|_| input.flush());
            }
        }
        if stopping.is_some_and(|started| started.elapsed() >= stop_timeout) {
            process.stop_tree().map_err(|error| format!("Cannot stop recording process tree: {error}"))?;
            return Err("Recording did not stop cleanly before the deadline; unfinished output was removed".to_owned());
        }
        update_capture(shared, &capture);
        thread::sleep(Duration::from_millis(20));
    };
    process.stop_tree().map_err(|error| format!("Cannot clean up recording process tree: {error}"))?;
    drop(process);
    let deadline = Instant::now() + Duration::from_secs(3);
    let stdout_result = finish_reader(stdout, deadline);
    let stderr_result = finish_reader(stderr, deadline);
    update_capture(shared, &capture);
    stdout_result?;
    stderr_result?;
    if !status.success() {
        return Err(format!("Recording encoder failed ({status}); see bounded diagnostics"));
    }
    // A successful exit and safe MP4 validation are mandatory even after Stop.
    let output = temporary.finalize_unique()?;
    Ok(Outcome::Completed { output, reason })
}