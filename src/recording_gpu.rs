use std::ffi::OsString;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use crate::ffmpeg::VerifiedFfmpeg;
use crate::gpu::{
    adapter_inventory, probe_with_arguments, GpuBrand, GpuReport, ProbeResult,
};
use crate::process::run_bounded;

/// Validated real-time H.264 profiles for recording, separate from adapter discovery.
pub fn video_arguments(backend: Option<GpuBrand>) -> Vec<OsString> {
    let options: &[&str] = match backend {
        None => &["-c:v", "libx264", "-preset", "fast", "-crf", "23", "-pix_fmt", "yuv420p"],
        Some(GpuBrand::Nvidia) => &[
            "-c:v", "h264_nvenc", "-preset", "p4", "-rc", "vbr",
            "-cq", "20", "-b:v", "0", "-pix_fmt", "nv12",
        ],
        Some(GpuBrand::Amd) => &[
            "-c:v", "h264_amf", "-usage", "lowlatency", "-quality", "speed",
            "-rc", "cqp", "-qp_i", "20", "-qp_p", "20", "-qp_b", "20",
            "-pix_fmt", "nv12",
        ],
        Some(GpuBrand::Intel) => &[
            "-c:v", "h264_qsv", "-preset", "veryfast", "-global_quality", "20",
            "-look_ahead", "0", "-pix_fmt", "nv12",
        ],
    };
    options.iter().map(OsString::from).collect()
}

pub fn probe_arguments(brand: GpuBrand, fps: u32) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = [
        "-hide_banner", "-nostdin", "-nostats", "-loglevel", "error",
        "-progress", "pipe:1", "-f", "lavfi", "-i",
    ].into_iter().map(OsString::from).collect();
    arguments.push(format!("color=c=black:s=1920x1080:r={fps}").into());
    arguments.extend(["-frames:v", "3", "-an"].into_iter().map(OsString::from));
    arguments.extend(video_arguments(Some(brand)));
    arguments.extend(["-f", "null", "-"].into_iter().map(OsString::from));
    arguments
}

/// Recording proof is constructible only here and is scoped to executable and FPS.
#[derive(Clone, Debug)]
pub struct RecordingGpuReport {
    inner: GpuReport,
    fps: u32,
}

impl RecordingGpuReport {
    pub fn backend_for(&self, executable: &VerifiedFfmpeg, fps: u32) -> Option<GpuBrand> {
        if self.inner.executable != *executable || self.fps != fps {
            return None;
        }
        GpuBrand::ALL.into_iter().find(|brand| self.inner.usable(*brand))
    }

    pub fn summary(&self) -> String {
        if let Some(brand) = self.backend_for(&self.inner.executable, self.fps) {
            format!("Recording GPU validated - {} at {} FPS", brand.label(), self.fps)
        } else {
            "No validated recording GPU profile - using CPU before capture".to_owned()
        }
    }

    fn reject(&mut self, brand: GpuBrand, reason: &str) {
        for probe in &mut self.inner.encoders {
            if probe.brand == brand {
                probe.result = ProbeResult::Failed(reason.chars().take(2048).collect());
            }
        }
    }
}

pub fn probe_recording(
    executable: &VerifiedFfmpeg,
    fps: u32,
) -> Result<RecordingGpuReport, String> {
    if !(1..=1000).contains(&fps) {
        return Err("Recording GPU validation requires 1 through 1000 FPS".to_owned());
    }
    let inner = probe_with_arguments(executable, adapter_inventory(), |command| {
        run_bounded(command, Duration::from_secs(8)).map_err(|error| error.to_string())
    }, |brand| probe_arguments(brand, fps))?;
    Ok(RecordingGpuReport { inner, fps })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ProbeKey {
    executable: VerifiedFfmpeg,
    fps: u32,
}

type Reply = Result<RecordingGpuReport, String>;

struct ActiveProbe {
    key: ProbeKey,
    receiver: Receiver<Reply>,
    obsolete: bool,
}

#[derive(Default)]
pub struct RecordingGpuService {
    requested: Option<ProbeKey>,
    rejected: Option<(VerifiedFfmpeg, Vec<(GpuBrand, String)>)>,
    active: Option<ActiveProbe>,
    report: Option<RecordingGpuReport>,
    error: Option<String>,
}

impl RecordingGpuService {
    pub fn select(&mut self, executable: Option<VerifiedFfmpeg>, fps: u32) {
        let requested = executable.filter(|_| (1..=1000).contains(&fps))
            .map(|executable| ProbeKey { executable, fps });
        if self.requested != requested {
            self.requested = requested;
            self.invalidate();
        }
    }

    pub fn recheck(&mut self) {
        self.rejected = None;
        self.invalidate();
    }

    fn invalidate(&mut self) {
        self.report = None;
        self.error = None;
        if let Some(active) = &mut self.active {
            active.obsolete = true;
        }
    }

    pub fn is_busy(&self) -> bool {
        self.active.is_some()
    }

    pub fn report_for(&self, executable: &VerifiedFfmpeg, fps: u32) -> Option<&RecordingGpuReport> {
        let key = self.requested.as_ref()?;
        if key.executable != *executable || key.fps != fps {
            return None;
        }
        self.report.as_ref().filter(|report| {
            report.inner.executable == *executable && report.fps == fps
        })
    }

    pub fn backend_for(&self, executable: &VerifiedFfmpeg, fps: u32) -> Option<GpuBrand> {
        let key = self.requested.as_ref()?;
        if key.executable != *executable || key.fps != fps {
            return None;
        }
        self.report.as_ref()?.backend_for(executable, fps)
    }

    /// Records a failed live attempt for future starts, without restarting capture.
    pub fn reject_backend(&mut self, executable: &VerifiedFfmpeg, fps: u32,
        brand: GpuBrand, reason: &str) {
        if self.rejected.as_ref().is_none_or(|(key, _)| key != executable) {
            self.rejected = Some((executable.clone(), Vec::new()));
        }
        let rejected = &mut self.rejected.as_mut().unwrap().1;
        if !rejected.iter().any(|(previous, _)| *previous == brand) {
            rejected.push((brand, reason.chars().take(2048).collect()));
        }
        if let Some(report) = &mut self.report {
            if report.inner.executable == *executable {
                report.reject(brand, reason);
            }
        }
        let _ = fps;
    }

    pub fn summary(&self) -> String {
        if self.requested.is_none() {
            return "Recording GPU disabled or target frame rate unresolved - using CPU".to_owned();
        }
        if self.is_busy() {
            return "Checking recording GPU profiles - using CPU until validated".to_owned();
        }
        if let Some(error) = &self.error {
            return format!("Recording GPU validation unavailable - using CPU: {error}");
        }
        self.report.as_ref().map(RecordingGpuReport::summary)
            .unwrap_or_else(|| "Recording GPU not yet validated - using CPU".to_owned())
    }

    fn collect(&mut self) {
        let Some(active) = &self.active else { return };
        let result = match active.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Recording GPU probe disconnected".to_owned()),
        };
        let current = !active.obsolete && self.requested.as_ref() == Some(&active.key);
        self.active = None;
        if current {
            match result {
                Ok(mut report) if self.requested.as_ref().is_some_and(|key| {
                    report.inner.executable == key.executable && report.fps == key.fps
                }) => {
                    if let Some((executable, rejected)) = &self.rejected {
                        if report.inner.executable == *executable {
                            for (brand, reason) in rejected {
                                report.reject(*brand, reason);
                            }
                        }
                    }
                    self.report = Some(report);
                }
                Ok(_) => self.error = Some("Recording GPU probe returned a mismatched snapshot".to_owned()),
                Err(error) => self.error = Some(error.chars().take(2048).collect()),
            }
        }
    }

    fn poll_with(&mut self, start: impl FnOnce(ProbeKey) -> Result<Receiver<Reply>, String>) {
        self.collect();
        if self.active.is_some() || self.report.is_some() || self.error.is_some() {
            return;
        }
        let Some(key) = self.requested.clone() else { return };
        match start(key.clone()) {
            Ok(receiver) => self.active = Some(ActiveProbe { key, receiver, obsolete: false }),
            Err(error) => self.error = Some(error.chars().take(2048).collect()),
        }
    }

    pub fn poll(&mut self) {
        self.poll_with(|key| {
            let (sender, receiver) = mpsc::sync_channel(1);
            thread::Builder::new().name("recording-gpu-probes".to_owned()).spawn(move || {
                let result = std::panic::catch_unwind(|| probe_recording(&key.executable, key.fps))
                    .unwrap_or_else(|_| Err("Recording GPU worker stopped unexpectedly".to_owned()));
                let _ = sender.send(result);
            }).map_err(|error| format!("Cannot start recording GPU validation: {error}"))?;
            Ok(receiver)
        });
    }
}

#[cfg(test)]
pub(crate) fn controlled_report(
    executable: VerifiedFfmpeg, fps: u32, brand: GpuBrand,
) -> RecordingGpuReport {
    let inner = GpuReport {
        executable, inventory: crate::gpu::AdapterInventory::default(),
        encoders: vec![crate::gpu::EncoderProbe { brand, result: ProbeResult::Usable }],
    };
    RecordingGpuReport { inner, fps }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_failure_survives_fps_changes_and_gpu_toggle_until_explicit_recheck() {
        let mut service = RecordingGpuService::default();
        service.select(Some(verified()), 60);
        let sender = start(&mut service);
        sender.send(Ok(report(60))).unwrap();
        service.collect();
        service.reject_backend(&verified(), 60, GpuBrand::Nvidia, "live encoder failure");
        service.select(None, 60);
        service.select(Some(verified()), 144);
        let sender = start(&mut service);
        sender.send(Ok(report(144))).unwrap();
        service.collect();
        assert_eq!(service.backend_for(&verified(), 144), Some(GpuBrand::Amd));
        service.recheck();
        let sender = start(&mut service);
        sender.send(Ok(report(144))).unwrap();
        service.collect();
        assert_eq!(service.backend_for(&verified(), 144), Some(GpuBrand::Nvidia));
    }
    use crate::gpu::{AdapterInventory, EncoderProbe};
    use crate::process::{CapturedOutput, ProcessOutput};

    fn verified() -> VerifiedFfmpeg {
        let path = std::env::current_exe().unwrap();
        let version = "controlled recording GPU fixture".to_owned();
        VerifiedFfmpeg { path, version, video_sync: crate::ffmpeg_compat::VideoSyncMode::FpsMode }
    }

    fn output(success: bool, text: &str) -> ProcessOutput {
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;
        #[cfg(not(windows))]
        use std::os::unix::process::ExitStatusExt;
        let status = std::process::ExitStatus::from_raw(if success { 0 } else { 256 | 1 });
        ProcessOutput {
            status, stdout: CapturedOutput { text: text.to_owned(), truncated: false },
            stderr: CapturedOutput { text: String::new(), truncated: false },
        }
    }

    fn report(fps: u32) -> RecordingGpuReport {
        let inner = GpuReport {
            executable: verified(), inventory: AdapterInventory::default(),
            encoders: GpuBrand::ALL.into_iter().map(|brand| EncoderProbe {
                brand, result: ProbeResult::Usable,
            }).collect(),
        };
        RecordingGpuReport { inner, fps }
    }

    fn start(service: &mut RecordingGpuService) -> mpsc::SyncSender<Reply> {
        let (sender, receiver) = mpsc::sync_channel(1);
        service.poll_with(|_| Ok(receiver));
        assert!(service.is_busy());
        sender
    }

    #[test]
    fn profiles_are_independent_and_use_recording_quality_and_speed() {
        let strings = |backend| video_arguments(backend).into_iter()
            .map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let nvidia = strings(Some(GpuBrand::Nvidia));
        assert!(nvidia.windows(2).any(|pair| pair == ["-preset", "p4"]));
        assert!(nvidia.windows(2).any(|pair| pair == ["-cq", "20"]));
        assert!(!nvidia.iter().any(|arg| arg == "p7" || arg == "-rc-lookahead"));
        let amd = strings(Some(GpuBrand::Amd));
        assert!(amd.windows(2).any(|pair| pair == ["-usage", "lowlatency"]));
        assert!(amd.windows(2).any(|pair| pair == ["-quality", "speed"]));
        assert!(amd.windows(2).any(|pair| pair == ["-qp_i", "20"]));
        assert!(!amd.contains(&"-cq".to_owned()));
        let intel = strings(Some(GpuBrand::Intel));
        assert!(intel.windows(2).any(|pair| pair == ["-preset", "veryfast"]));
        assert!(intel.windows(2).any(|pair| pair == ["-global_quality", "20"]));
        assert!(intel.windows(2).any(|pair| pair == ["-look_ahead", "0"]));
        assert!(!intel.contains(&"-qp_i".to_owned()));
        let cpu = strings(None);
        assert!(cpu.windows(2).any(|pair| pair == ["-preset", "fast"]));
        assert!(cpu.windows(2).any(|pair| pair == ["-crf", "23"]));
    }

    #[test]
    fn recording_probes_use_generated_frames_and_full_recording_profile() {
        let mut calls = 0;
        let inner = probe_with_arguments(&verified(), AdapterInventory::default(), |command| {
            calls += 1;
            let args: Vec<_> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
            if calls == 1 {
                return Ok(output(true, " V..... h264_nvenc NVIDIA\n V..... h264_amf AMD\n"));
            }
            assert!(args.contains(&"color=c=black:s=1920x1080:r=144".to_owned()));
            assert!(args.windows(2).any(|pair| pair == ["-frames:v", "3"]));
            assert!(!args.iter().any(|arg| arg == "gdigrab" || arg == "dshow"));
            if args.contains(&"h264_nvenc".to_owned()) {
                assert!(args.windows(2).any(|pair| pair == ["-preset", "p4"]));
                Ok(output(false, "frame=3\nprogress=end\n"))
            } else {
                assert!(args.windows(2).any(|pair| pair == ["-quality", "speed"]));
                Ok(output(true, "frame=3\nprogress=end\n"))
            }
        }, |brand| probe_arguments(brand, 144)).unwrap();
        let report = RecordingGpuReport { inner, fps: 144 };
        assert_eq!(calls, 3);
        assert_eq!(report.backend_for(&verified(), 144), Some(GpuBrand::Amd));
        assert_eq!(report.backend_for(&verified(), 60), None);
    }

    #[test]
    fn snapshot_mismatch_and_failed_frame_evidence_do_not_authorize_gpu() {
        let mut executable = verified();
        executable.version.push_str(" changed");
        assert_eq!(report(60).backend_for(&executable, 60), None);
        let inner = probe_with_arguments(&verified(), AdapterInventory::default(), |command| {
            if command.get_args().any(|arg| arg == "-encoders") {
                Ok(output(true, " V..... h264_nvenc NVIDIA\n"))
            } else {
                Ok(output(true, "progress=end\n"))
            }
        }, |brand| probe_arguments(brand, 60)).unwrap();
        assert_eq!(RecordingGpuReport { inner, fps: 60 }.backend_for(&verified(), 60), None);
        assert!(probe_recording(&verified(), 0).is_err());
        assert!(probe_recording(&verified(), 1001).is_err());
    }

    #[test]
    fn unverified_profiles_choose_cpu_and_only_one_probe_runs() {
        let mut service = RecordingGpuService::default();
        service.select(Some(verified()), 60);
        assert_eq!(service.backend_for(&verified(), 60), None);
        let sender = start(&mut service);
        service.select(Some(verified()), 144);
        service.poll_with(|_| panic!("must drain previous probe"));
        sender.send(Ok(report(60))).unwrap();
        service.collect();
        assert!(service.report.is_none());
        let sender = start(&mut service);
        sender.send(Ok(report(144))).unwrap();
        service.collect();
        assert_eq!(service.backend_for(&verified(), 144), Some(GpuBrand::Nvidia));
        assert_eq!(service.backend_for(&verified(), 60), None);
    }

    #[test]
    fn failed_live_backend_is_excluded_until_recheck_without_restarting_capture() {
        let mut service = RecordingGpuService::default();
        service.select(Some(verified()), 60);
        let sender = start(&mut service);
        sender.send(Ok(report(60))).unwrap();
        service.collect();
        for brand in GpuBrand::ALL {
            assert_eq!(service.backend_for(&verified(), 60), Some(brand));
            service.reject_backend(&verified(), 60, brand, "controlled live failure");
        }
        assert_eq!(service.backend_for(&verified(), 60), None);
        service.poll_with(|_| panic!("rejected backends must not automatically revalidate"));
        service.recheck();
        assert!(service.report.is_none());
        let _sender = start(&mut service);
    }

    #[test]
    fn recheck_and_a_to_b_to_a_cannot_revive_stale_results() {
        let mut service = RecordingGpuService::default();
        service.select(Some(verified()), 60);
        let sender = start(&mut service);
        service.select(Some(verified()), 30);
        service.select(Some(verified()), 60);
        sender.send(Ok(report(60))).unwrap();
        service.collect();
        assert!(service.report.is_none());
        let sender = start(&mut service);
        service.recheck();
        service.poll_with(|_| panic!("recheck cannot overlap workers"));
        sender.send(Ok(report(60))).unwrap();
        service.collect();
        assert!(service.report.is_none());
    }

    #[test]
    fn mismatched_results_and_disconnects_remain_failed_until_recheck() {
        let mut service = RecordingGpuService::default();
        service.select(Some(verified()), 60);
        let sender = start(&mut service);
        sender.send(Ok(report(30))).unwrap();
        service.collect();
        assert!(service.summary().contains("mismatched"));
        service.poll_with(|_| panic!("failure must not loop"));
        service.recheck();
        let sender = start(&mut service);
        drop(sender);
        service.collect();
        assert!(service.summary().contains("disconnected"));
        service.select(None, 60);
        assert_eq!(service.backend_for(&verified(), 60), None);
    }

    #[cfg(windows)]
    #[test]
    fn supplied_ffmpeg_probes_only_generated_recording_frames() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ffmpeg.exe");
        let executable = crate::ffmpeg::validate_executable(&path).unwrap();
        let report = probe_recording(&executable, 60).unwrap();
        assert_eq!(report.inner.encoders.len(), 3);
        for probe in report.inner.encoders {
            if let ProbeResult::Failed(reason) = probe.result {
                assert!(reason.chars().count() <= 2048);
            }
        }
    }
}