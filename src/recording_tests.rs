use super::*;
use std::fs;
use std::io::Read;
use std::sync::atomic::{AtomicU64, AtomicUsize};
use crate::capture::{CaptureRect, MonitorInfo};
use crate::settings::RecordingFrameRate;

const MODE: &str = "RECORDER_RECORDING_FIXTURE";
const TEMPORARY: &str = "RECORDER_RECORDING_TEMPORARY";
const DESTINATION: &str = "RECORDER_RECORDING_DESTINATION";
static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn reserve(directory: PathBuf) -> std::io::Result<Self> {
        fs::create_dir(&directory)?;
        let mut owned = Self(directory);
        owned.0 = owned.0.canonicalize()?;
        Ok(owned)
    }

    fn new() -> Self {
        loop {
            let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let directory = std::env::temp_dir().join(format!(
                "recorder-recording-{}-{sequence}", std::process::id(),
            ));
            match Self::reserve(directory) {
                Ok(owned) => return owned,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("Cannot reserve owned recording fixture: {error}"),
            }
        }
    }

    fn assert_no_temporaries(&self) {
        assert!(fs::read_dir(&self.0).unwrap().all(|entry| {
            !is_internal_temporary(&entry.unwrap().path())
        }));
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("Owned recording fixture cleanup failed");
    }
}

fn audio_report(executable: VerifiedFfmpeg) -> crate::audio::AudioReport {
    let id = "alt:generated-fixture".to_owned();
    let name = "Generated fixture, not a physical device".to_owned();
    let input_name = "generated-fixture".to_owned();
    crate::audio::AudioReport {
        executable, devices: vec![crate::audio::AudioDevice { id: id.clone(), name, input_name }],
        default_device_id: Some(id), default_endpoint: Some("controlled endpoint".to_owned()),
        default_error: None, warnings: Vec::new(),
    }
}

#[test]
fn resolved_audio_is_snapshotted_and_selected_stream_is_mandatory() {
    let directory = TestDirectory::new();
    let original = request(&directory);
    let mut report = audio_report(original.ffmpeg.clone());
    let mut settings = original.settings.clone();
    settings.audio = RecordingAudio::DefaultRecordingDevice;
    let snapshot = RecordingRequest::from_resources(original.ffmpeg.clone(),
        original.target.clone(), settings.clone(), Some(&report), None).unwrap();
    report.devices.clear();
    settings.audio = RecordingAudio::NoSound;
    assert!(matches!(snapshot.audio, crate::audio::AudioPlan::DirectShow { .. }));
    let args = recording_arguments(&snapshot, &directory.0.join(".recorder-audio.partial.mp4")).unwrap();
    assert!(args.windows(2).any(|pair| pair == ["-map", "1:a:0"]));
    assert!(args.windows(2).any(|pair| pair == ["-c:a", "aac"]));
    assert!(args.windows(2).any(|pair| pair == ["-b:a", "128k"]));
    assert!(args.windows(2).any(|pair| pair == ["-ar", "48000"]));
    assert!(!args.iter().any(|arg| arg == "-an" || arg == "1:a:0?"));
    assert_eq!(snapshot.settings.audio, RecordingAudio::DefaultRecordingDevice);
    assert_eq!(settings.audio, RecordingAudio::NoSound);
}

#[test]
fn explicit_audio_requires_exact_identity_and_executable() {
    let directory = TestDirectory::new();
    let original = request(&directory);
    let mut report = audio_report(original.ffmpeg.clone());
    let mut settings = original.settings.clone();
    settings.audio = RecordingAudio::Device;
    settings.audio_device_id = Some("alt:generated-fixture".to_owned());
    report.default_device_id = None;
    report.default_error = Some("No Windows default fixture".to_owned());
    assert!(RecordingRequest::from_resources(original.ffmpeg.clone(), original.target.clone(),
        settings.clone(), Some(&report), None).is_ok());
    settings.audio_device_id = Some("missing-input".to_owned());
    assert!(RecordingRequest::from_resources(original.ffmpeg.clone(), original.target.clone(),
        settings.clone(), Some(&report), None).is_err());
    settings.audio_device_id = Some("alt:generated-fixture".to_owned());
    report.executable.version.push_str(" changed");
    assert!(RecordingRequest::from_resources(original.ffmpeg.clone(), original.target.clone(),
        settings, Some(&report), None).is_err());
    let mut settings = original.settings.clone();
    settings.audio = RecordingAudio::DefaultRecordingDevice;
    assert!(RecordingRequest::from_resources(original.ffmpeg, original.target,
        settings, None, None).is_err());
}

#[test]
fn recording_gpu_requires_matching_proof_and_respects_cpu_override() {
    let directory = TestDirectory::new();
    let original = request(&directory);
    let proof = crate::recording_gpu::controlled_report(original.ffmpeg.clone(), 30, GpuBrand::Nvidia);
    let mut snapshot = RecordingRequest::from_resources(original.ffmpeg.clone(), original.target.clone(),
        original.settings.clone(), None, Some(&proof)).unwrap();
    assert_eq!(snapshot.backend, Some(GpuBrand::Nvidia));
    let temporary = directory.0.join(".recorder-profile.partial.mp4");
    let args = recording_arguments(&snapshot, &temporary).unwrap();
    assert!(args.windows(2).any(|pair| pair == ["-preset", "p4"]));
    assert!(args.windows(2).any(|pair| pair == ["-cq", "20"]));
    assert!(!args.iter().any(|arg| arg == "p7" || arg == "slow"));
    snapshot.fps = 60;
    assert!(recording_arguments(&snapshot, &temporary).is_err());
    let mut settings = original.settings.clone();
    settings.use_gpu = false;
    let cpu = RecordingRequest::from_resources(original.ffmpeg.clone(), original.target.clone(),
        settings, None, Some(&proof)).unwrap();
    assert_eq!(cpu.backend, None);
    let other_rate = crate::recording_gpu::controlled_report(original.ffmpeg.clone(), 60, GpuBrand::Nvidia);
    let cpu = RecordingRequest::from_resources(original.ffmpeg.clone(), original.target.clone(),
        original.settings.clone(), None, Some(&other_rate)).unwrap();
    assert_eq!(cpu.backend, None);
    let mut forged = original;
    forged.backend = Some(GpuBrand::Nvidia);
    assert!(recording_arguments(&forged, &temporary).is_err());
    assert!(service("success").start(forged).is_err());
}

#[test]
fn failed_live_gpu_attempt_runs_once_without_cpu_restart() {
    let directory = TestDirectory::new();
    let original = request(&directory);
    let proof = crate::recording_gpu::controlled_report(original.ffmpeg.clone(), 30, GpuBrand::Nvidia);
    let snapshot = RecordingRequest::from_resources(original.ffmpeg, original.target,
        original.settings, None, Some(&proof)).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    let mut service = service("failure");
    service.factory = Arc::new(move |request, temporary, destination| {
        observed.fetch_add(1, Ordering::SeqCst);
        assert_eq!(request.backend, Some(GpuBrand::Nvidia));
        Ok(fixture_command("failure", temporary, destination))
    });
    service.start(snapshot).unwrap();
    let view = finished(&service);
    assert_eq!(view.phase, RecordingPhase::Failed);
    assert_eq!(view.backend, Some(GpuBrand::Nvidia));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(view.output.is_none());
    directory.assert_no_temporaries();
}

#[test]
fn supplied_ffmpeg_generated_audio_video_stops_and_decodes_without_devices() {
    use crate::process::run_bounded;
    let directory = TestDirectory::new();
    let original = request(&directory);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ffmpeg.exe");
    let ffmpeg = crate::ffmpeg::validate_executable(&path).unwrap();
    let report = audio_report(ffmpeg.clone());
    let mut settings = original.settings;
    settings.audio = RecordingAudio::DefaultRecordingDevice;
    settings.use_gpu = false;
    let snapshot = RecordingRequest::from_resources(ffmpeg.clone(), original.target,
        settings, Some(&report), None).unwrap();
    let mut service = service("unused");
    service.factory = Arc::new(|request, temporary, _| {
        let mut args = recording_arguments(request, temporary)?;
        let first_input = args.iter().position(|arg| arg == "-f").unwrap();
        let first_map = args.iter().position(|arg| arg == "-map").unwrap();
        args.splice(first_input..first_map, [
            "-re", "-f", "lavfi", "-i", "testsrc2=size=160x120:rate=12",
            "-re", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000",
        ].into_iter().map(OsString::from));
        assert!(!args.iter().any(|arg| arg == "gdigrab" || arg == "dshow" || arg == "desktop"));
        let mut command = Command::new(&request.ffmpeg.path);
        command.args(args);
        Ok(command)
    });
    service.start(snapshot).unwrap();
    wait_for(&service, |view| view.progress.frame.unwrap_or(0) >= 3);
    service.stop();
    let view = finished(&service);
    assert_eq!(view.phase, RecordingPhase::Completed, "{view:?}");
    let saved = view.output.unwrap();
    let mut decode = Command::new(&ffmpeg.path);
    decode.args(["-hide_banner", "-nostdin", "-v", "error", "-xerror", "-i"])
        .arg(&saved).args(["-map", "0:v:0", "-map", "0:a:0", "-f", "null", "-"]);
    let decoded = run_bounded(decode, Duration::from_secs(20)).unwrap();
    assert!(decoded.status.success(), "{}", decoded.stderr.text);
    directory.assert_no_temporaries();
}

fn request(directory: &TestDirectory) -> RecordingRequest {
    let path = std::env::current_exe().unwrap();
    let version = "controlled recording fixture, not FFmpeg".to_owned();
    let ffmpeg = VerifiedFfmpeg { path, version, video_sync: crate::ffmpeg_compat::VideoSyncMode::FpsMode };
    let bounds = CaptureRect::new(0, 0, 640, 480).unwrap();
    let monitor = MonitorInfo {
        id: "controlled monitor fixture".to_owned(),
        bounds, refresh_rate: Some(60), primary: true,
    };
    let mut settings = RecordingSettings::default();
    settings.audio = RecordingAudio::NoSound;
    settings.frame_rate = RecordingFrameRate::Fixed(30);
    settings.output_folder = Some(directory.0.clone());
    RecordingRequest {
        ffmpeg, target: CaptureTarget::Screen { monitor, region: bounds },
        settings, fps: 30, lock_monitor_rate: false, backend: None,
        audio: crate::audio::AudioPlan::NoSound, gpu_proof: None,
    }
}

fn fixture_command(mode: &str, temporary: &Path, destination: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "recording::tests::recording_fixture", "--nocapture"])
        .env(MODE, mode).env(TEMPORARY, temporary).env(DESTINATION, destination);
    command
}

fn service(mode: &'static str) -> RecordingService {
    let mut service = RecordingService::default();
    service.factory = Arc::new(move |_, temporary, destination| {
        Ok(fixture_command(mode, temporary, destination))
    });
    service.validator = Arc::new(|_, _| Ok(()));
    service.stop_timeout = Duration::from_secs(2);
    service.validation_interval = Duration::from_millis(20);
    service
}

fn wait_for(service: &RecordingService, predicate: impl Fn(&RecordingView) -> bool) -> RecordingView {
    // Cold native child creation can outlast an ordinary state-transition wait.
    // Extend only initial preparation, never the production Stop deadline or the
    // post-preparation fixture assertions.
    let preparation_deadline = Instant::now() + Duration::from_secs(40);
    let mut active_deadline = None;
    loop {
        let view = service.view();
        if predicate(&view) { return view; }
        let deadline = if view.phase == RecordingPhase::Preparing && active_deadline.is_none() {
            preparation_deadline
        } else {
            *active_deadline.get_or_insert_with(|| Instant::now() + Duration::from_secs(10))
        };
        assert!(Instant::now() < deadline, "Recording fixture timed out: {view:?}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn finished(service: &RecordingService) -> RecordingView {
    wait_for(service, |view| !view.phase.is_active())
}

fn structural_fixture() -> Vec<u8> {
    let mut bytes = Vec::new();
    for (kind, payload) in [
        (b"ftyp", b"isom0000".as_slice()),
        (b"moov", b"x".as_slice()),
        (b"mdat", b"x".as_slice()),
    ] {
        bytes.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(payload);
    }
    bytes
}

#[test]
fn recording_fixture() {
    let Ok(mode) = std::env::var(MODE) else { return };
    let temporary = PathBuf::from(std::env::var_os(TEMPORARY).unwrap());
    let destination = PathBuf::from(std::env::var_os(DESTINATION).unwrap());
    fs::write(&temporary, structural_fixture()).unwrap();
    if mode == "large" {
        std::io::stdout().write_all(&vec![b'P'; 300_000]).unwrap();
        println!();
        std::io::stderr().write_all(&vec![b'E'; 300_000]).unwrap();
        eprintln!();
    }
    println!("frame=1");
    println!("out_time_us=100000");
    std::io::stdout().flush().unwrap();
    if mode == "ignore-stop" {
        thread::sleep(Duration::from_secs(30));
        return;
    }
    if mode == "failure" {
        println!("progress=end");
        std::io::stdout().flush().unwrap();
        eprintln!("intentional recording failure");
        std::process::exit(7);
    }
    let mut quit = String::new();
    std::io::stdin().read_to_string(&mut quit).unwrap();
    assert!(quit.contains('q'), "Stop must use the graceful quit protocol");
    if mode == "invalid" {
        fs::write(&temporary, b"not an MP4").unwrap();
    }
    if mode == "race" {
        fs::write(destination, b"racing recording writer").unwrap();
    }
    println!("progress=end");
    std::io::stdout().flush().unwrap();
}

#[test]
fn automatic_frame_rate_uses_the_selected_target_and_is_a_snapshot() {
    let directory = TestDirectory::new();
    let original = request(&directory);
    let mut settings = original.settings.clone();
    settings.frame_rate = RecordingFrameRate::Auto;
    let snapshot = RecordingRequest::from_settings(
        original.ffmpeg.clone(), original.target.clone(), settings.clone(),
    ).unwrap();
    settings.frame_rate = RecordingFrameRate::Fixed(24);
    assert_eq!(snapshot.fps, 60);
    assert!(snapshot.lock_monitor_rate);
    assert_eq!(snapshot.settings.frame_rate, RecordingFrameRate::Auto);
    assert_eq!(settings.frame_rate, RecordingFrameRate::Fixed(24));
}

#[test]
fn unknown_auto_rate_is_not_silently_replaced_by_a_fixed_rate() {
    let directory = TestDirectory::new();
    let mut original = request(&directory);
    if let CaptureTarget::Screen { monitor, .. } = &mut original.target {
        monitor.refresh_rate = None;
    }
    original.settings.frame_rate = RecordingFrameRate::Auto;
    assert!(RecordingRequest::from_settings(
        original.ffmpeg.clone(), original.target.clone(), original.settings.clone(),
    ).is_err());
    original.settings.frame_rate = RecordingFrameRate::Fixed(50);
    let manual = RecordingRequest::from_settings(
        original.ffmpeg, original.target, original.settings,
    ).unwrap();
    assert_eq!(manual.fps, 50);
    assert!(!manual.lock_monitor_rate);
}

#[test]
fn default_output_folder_is_created_during_preparation_and_reused() {
    let directory = TestDirectory::new();
    let executable_directory = directory.0.join("application with spaces");
    std::fs::create_dir(&executable_directory).unwrap();
    let executable = executable_directory.join("Recorder.exe");
    let expected = executable_directory.join("Recordings");
    assert!(!expected.exists());

    let prepared = prepare_recording_output_folder(None, || Ok(executable.clone())).unwrap();
    assert!(expected.is_dir());
    assert_eq!(prepared, expected.canonicalize().unwrap());
    let retained = expected.join("keep.txt");
    std::fs::write(&retained, b"existing recording data").unwrap();
    let repeated = prepare_recording_output_folder(None, || Ok(executable.clone())).unwrap();
    assert_eq!(prepared, repeated);
    assert_eq!(std::fs::read(retained).unwrap(), b"existing recording data");
}

#[test]
fn selected_output_folder_does_not_create_default_or_missing_selected_folders() {
    let directory = TestDirectory::new();
    let selected = directory.0.join("chosen folder");
    std::fs::create_dir(&selected).unwrap();
    let prepared = prepare_recording_output_folder(Some(selected.as_path()), || {
        Err(std::io::Error::new(
            std::io::ErrorKind::Other, "Explicit selection must not inspect executable location",
        ))
    }).unwrap();
    assert_eq!(prepared, selected.canonicalize().unwrap());
    assert!(!directory.0.join("Recordings").exists());

    let missing = directory.0.join("missing chosen folder");
    assert!(prepare_recording_output_folder(Some(missing.as_path()), || {
        Err(std::io::Error::new(
            std::io::ErrorKind::Other, "Explicit selection must not use the default",
        ))
    }).is_err());
    assert!(!missing.exists());
    assert!(!directory.0.join("Recordings").exists());
}

#[test]
fn default_output_folder_does_not_replace_an_existing_file() {
    let directory = TestDirectory::new();
    let blocked = directory.0.join("Recordings");
    std::fs::write(&blocked, b"do not replace").unwrap();
    assert!(prepare_recording_output_folder(None, || {
        Ok(directory.0.join("Recorder.exe"))
    }).is_err());
    assert_eq!(std::fs::read(blocked).unwrap(), b"do not replace");
}

#[test]
fn request_snapshot_accepts_default_output_folder_and_requires_supported_audio() {
    let directory = TestDirectory::new();
    let original = request(&directory);
    let mut settings = original.settings.clone();
    settings.output_folder = None;
    let snapshot = RecordingRequest::from_settings(
        original.ffmpeg.clone(), original.target.clone(), settings,
    ).unwrap();
    assert!(snapshot.settings.output_folder.is_none());

    let mut settings = original.settings.clone();
    settings.output_folder = Some(PathBuf::from("relative-recordings"));
    assert!(RecordingRequest::from_settings(
        original.ffmpeg.clone(), original.target.clone(), settings,
    ).is_err());

    let mut settings = original.settings.clone();
    settings.audio = RecordingAudio::DefaultRecordingDevice;
    assert!(RecordingRequest::from_settings(original.ffmpeg, original.target, settings).is_err());
}

#[test]
fn recording_profile_is_fast_independent_and_keeps_pointer_and_frame_rate_arguments() {
    let directory = TestDirectory::new();
    let temporary = directory.0.join(".recorder-recording.partial.mp4");
    for fps in [24, 25, 30, 50, 60, 120] {
        let mut request = request(&directory);
        request.fps = fps;
        request.settings.frame_rate = RecordingFrameRate::Fixed(u16::try_from(fps).expect("Test FPS fits u16"));
        let args = recording_arguments(&request, &temporary).unwrap();
        let rate = fps.to_string();
        assert!(args.windows(2).any(|pair| pair == ["-preset", "fast"]));
        assert!(args.windows(2).any(|pair| pair == ["-crf", "23"]));
        assert!(args.windows(2).any(|pair| pair[0] == "-framerate" && pair[1] == rate.as_str()));
        assert!(args.windows(2).any(|pair| pair == ["-draw_mouse", "1"]));
        let output_rate = args.iter().position(|arg| arg == "-r").expect("Explicit output FPS");
        let last_input = args.iter().rposition(|arg| arg == "-i").unwrap();
        assert!(output_rate > last_input, "Recording FPS must be an output option");
        assert_eq!(args.iter().filter(|arg| *arg == "-r").count(), 1);
        assert_eq!(args[output_rate + 1], OsString::from(rate));
        assert!(!args.iter().any(|arg| arg == "slow" || arg == "-nostdin"));
        assert!(!args.iter().any(|arg| arg == "-thread_queue_size"));
        assert_eq!(args.last().unwrap(), temporary.as_os_str());
    }
}

#[test]
fn graceful_stop_finalizes_output_and_freezes_elapsed_time() {
    let directory = TestDirectory::new();
    let mut service = service("success");
    service.start(request(&directory)).unwrap();
    wait_for(&service, |view| view.progress.frame == Some(1));
    assert!(service.is_active());
    assert!(service.start(request(&directory)).is_err());
    service.stop();
    let view = finished(&service);
    assert_eq!(view.phase, RecordingPhase::Completed, "{view:?}");
    assert!(view.output.as_ref().unwrap().is_file());
    assert!(view.elapsed > Duration::ZERO);
    assert!(view.progress.stream_finished);
    let elapsed = view.elapsed;
    thread::sleep(Duration::from_millis(20));
    assert_eq!(service.view().elapsed, elapsed);
    directory.assert_no_temporaries();
}

#[test]
fn recording_failure_after_progress_end_does_not_finalize() {
    let directory = TestDirectory::new();
    let mut service = service("failure");
    service.start(request(&directory)).unwrap();
    let view = finished(&service);
    assert_eq!(view.phase, RecordingPhase::Failed);
    assert!(view.progress.stream_finished);
    assert!(view.output.is_none());
    assert!(view.diagnostics.contains("intentional recording failure"));
    directory.assert_no_temporaries();
}

#[test]
fn successful_exit_with_invalid_recording_is_not_completed() {
    let directory = TestDirectory::new();
    let mut service = service("invalid");
    service.start(request(&directory)).unwrap();
    wait_for(&service, |view| view.progress.frame == Some(1));
    service.stop();
    assert_eq!(finished(&service).phase, RecordingPhase::Failed);
    directory.assert_no_temporaries();
}

#[test]
fn unresponsive_stop_terminates_the_tree_and_removes_unfinished_output() {
    let directory = TestDirectory::new();
    let mut service = service("ignore-stop");
    service.stop_timeout = Duration::from_millis(150);
    service.start(request(&directory)).unwrap();
    wait_for(&service, |view| view.progress.frame == Some(1));
    service.stop();
    let view = finished(&service);
    assert_eq!(view.phase, RecordingPhase::Failed);
    assert!(view.detail.contains("deadline"));
    assert!(view.output.is_none());
    directory.assert_no_temporaries();
}

#[test]
fn target_change_gracefully_stops_and_preserves_the_recorded_part_with_a_reason() {
    let directory = TestDirectory::new();
    let mut service = service("success");
    let checks = AtomicUsize::new(0);
    service.validator = Arc::new(move |_, _| {
        if checks.fetch_add(1, Ordering::SeqCst) == 0 {
            Ok(())
        } else {
            Err(crate::capture::WINDOW_RESIZED_STOP_REASON.to_owned())
        }
    });
    service.start(request(&directory)).unwrap();
    let view = finished(&service);
    assert_eq!(view.phase, RecordingPhase::Completed, "{view:?}");
    assert_eq!(view.stop_reason.as_deref(), Some(crate::capture::WINDOW_RESIZED_STOP_REASON));
    assert!(view.output.as_ref().unwrap().is_file());
    directory.assert_no_temporaries();
}

#[test]
fn recording_finalization_preserves_a_racing_timestamp_writer() {
    let directory = TestDirectory::new();
    let mut service = service("race");
    service.start(request(&directory)).unwrap();
    wait_for(&service, |view| view.progress.frame == Some(1));
    service.stop();
    let view = finished(&service);
    assert_eq!(view.phase, RecordingPhase::Completed);
    let saved = view.output.unwrap();
    let other = fs::read_dir(&directory.0).unwrap().map(|entry| entry.unwrap().path())
        .find(|path| *path != saved).unwrap();
    assert_eq!(fs::read(other).unwrap(), b"racing recording writer");
    assert!(saved.file_name().unwrap().to_string_lossy().ends_with("-2.mp4"));
    directory.assert_no_temporaries();
}

#[test]
fn shutdown_gracefully_finishes_an_active_recording() {
    let directory = TestDirectory::new();
    let mut service = service("success");
    service.start(request(&directory)).unwrap();
    wait_for(&service, |view| view.progress.frame == Some(1));
    service.shutdown();
    assert_eq!(service.view().phase, RecordingPhase::Completed);
    directory.assert_no_temporaries();
}

#[test]
fn large_recording_output_does_not_block_stop_or_bypass_retention_limits() {
    let directory = TestDirectory::new();
    let mut service = service("large");
    service.start(request(&directory)).unwrap();
    wait_for(&service, |view| view.progress.frame == Some(1));
    service.stop();
    let view = finished(&service);
    assert_eq!(view.phase, RecordingPhase::Completed);
    assert!(view.diagnostics.len() <= 16 * 1024);
    directory.assert_no_temporaries();
}

#[test]
fn unsupported_audio_and_relative_executables_fail_before_starting() {
    let directory = TestDirectory::new();
    let mut service = service("success");
    let mut request = request(&directory);
    request.settings.audio = RecordingAudio::DefaultRecordingDevice;
    assert!(service.start(request.clone()).is_err());
    request.settings.audio = RecordingAudio::NoSound;
    request.ffmpeg.path = PathBuf::from("relative.exe");
    assert!(service.start(request).is_err());
    assert!(!service.is_active());
}

#[test]
fn supplied_ffmpeg_generated_recording_stops_and_decodes_without_desktop_capture() {
    use crate::process::run_bounded;
    let directory = TestDirectory::new();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ffmpeg.exe").canonicalize().unwrap();
    let executable = crate::ffmpeg::validate_executable(&path)
        .expect("Generated recording requires validated trusted project-root FFmpeg");
    let mut request = request(&directory);
    request.ffmpeg = executable;
    request.fps = 120;
    request.settings.frame_rate = RecordingFrameRate::Fixed(120);
    let mut service = service("unused");
    service.factory = Arc::new(|request, temporary, _| {
        let mut args = recording_arguments(request, temporary)?;
        let first_input = args.iter().position(|arg| arg == "-f").unwrap();
        let output_map = args.iter().position(|arg| arg == "-map").unwrap();
        args.splice(first_input..output_map, [
            "-re", "-f", "lavfi", "-i",
            "testsrc2=size=160x120:rate=120:duration=2,settb=expr=1/1000000",
        ].into_iter().map(OsString::from));
        assert!(!args.iter().any(|arg| arg == "gdigrab" || arg == "desktop"));
        let mut command = Command::new(&request.ffmpeg.path);
        command.args(args);
        Ok(command)
    });
    let executable = request.ffmpeg.path.clone();
    service.start(request).unwrap();
    wait_for(&service, |view| view.progress.frame.unwrap_or(0) >= 30);
    service.stop();
    let view = finished(&service);
    assert_eq!(view.phase, RecordingPhase::Completed, "{view:?}");
    let mut decode = Command::new(executable);
    decode.args([
        "-hide_banner", "-nostdin", "-v", "error", "-xerror",
        "-progress", "pipe:1", "-i",
    ]).arg(view.output.unwrap()).args(["-map", "0:v:0", "-f", "null", "-"]);
    let decoded = run_bounded(decode, Duration::from_secs(20)).unwrap();
    assert!(decoded.status.success(), "{}", decoded.stderr.text);
    let frames = decoded.stdout.text.lines().filter_map(|line| {
        line.strip_prefix("frame=")?.trim().parse::<u64>().ok()
    }).last().expect("Decoded frame count");
    let duration_us = decoded.stdout.text.lines().filter_map(|line| {
        line.strip_prefix("out_time_us=")?.trim().parse::<u64>().ok()
    }).last().expect("Decoded video duration");
    assert!((30..=242).contains(&frames), "Unexpected decoded frame count: {frames}");
    assert!(duration_us > 0 && duration_us <= 2_100_000,
        "Unexpected decoded duration: {duration_us} us");
    let expected_frames = duration_us as f64 * 120.0 / 1_000_000.0;
    assert!((frames as f64 - expected_frames).abs() <= 2.0,
        "120 FPS timing mismatch: {frames} frames over {duration_us} us");
    directory.assert_no_temporaries();
}

#[test]
fn recording_fixture_reservation_refuses_collisions_and_cleans_success_and_unwinding() {
    let parent = TestDirectory::new();
    let collision = parent.0.join("preexisting");
    fs::create_dir(&collision).unwrap();
    let sentinel = collision.join("unrelated.txt");
    fs::write(&sentinel, b"preserve unrelated content").unwrap();
    let error = TestDirectory::reserve(collision.clone()).err().expect("Must refuse occupied names");
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&sentinel).unwrap(), b"preserve unrelated content");
    let success = parent.0.join("owned-success");
    {
        let owned = TestDirectory::reserve(success.clone()).unwrap();
        fs::write(owned.0.join("fixture.txt"), b"owned fixture").unwrap();
    }
    assert!(!success.exists());
    let failed = parent.0.join("owned-unwind");
    let failure = std::panic::catch_unwind(|| {
        let owned = TestDirectory::reserve(failed.clone()).unwrap();
        fs::write(owned.0.join("fixture.txt"), b"owned fixture").unwrap();
        panic!("Induced fixture assertion failure");
    });
    assert!(failure.is_err());
    assert!(!failed.exists());
    assert_eq!(fs::read(&sentinel).unwrap(), b"preserve unrelated content");
    assert!(collision.is_dir());
}