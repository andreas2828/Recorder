use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use crate::audio::{discover_audio, AudioReport};
use crate::ffmpeg::VerifiedFfmpeg;

type DiscoveryReply = Result<AudioReport, String>;

struct ActiveDiscovery {
    executable: VerifiedFfmpeg,
    receiver: Receiver<DiscoveryReply>,
    obsolete: bool,
}

/// One background inventory at a time; never opens a recording stream.
#[derive(Default)]
pub struct AudioService {
    requested: Option<VerifiedFfmpeg>,
    active: Option<ActiveDiscovery>,
    report: Option<AudioReport>,
    error: Option<String>,
}

impl AudioService {
    pub fn select(&mut self, executable: Option<VerifiedFfmpeg>) {
        if self.requested != executable {
            self.requested = executable;
            self.invalidate();
        }
    }

    fn invalidate(&mut self) {
        self.report = None;
        self.error = None;
        if let Some(active) = &mut self.active {
            // Returning to the original path must not revive an old inventory.
            active.obsolete = true;
        }
    }

    pub fn recheck(&mut self) {
        self.invalidate();
    }

    pub fn is_busy(&self) -> bool {
        self.active.is_some()
    }

    pub fn report(&self) -> Option<&AudioReport> {
        self.report.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn with_report(report: AudioReport) -> Self {
        Self { requested: Some(report.executable.clone()), report: Some(report), ..Self::default() }
    }

    pub fn report_for(&self, executable: &VerifiedFfmpeg) -> Option<&AudioReport> {
        self.report.as_ref().filter(|report| {
            self.requested.as_ref() == Some(executable) && report.executable == *executable
        })
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn collect(&mut self) {
        let Some(active) = &self.active else { return };
        let result = match active.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Audio discovery worker disconnected".to_owned()),
        };
        let current = !active.obsolete && self.requested.as_ref() == Some(&active.executable);
        self.active = None;
        if current {
            match result {
                Ok(report) if self.requested.as_ref() == Some(&report.executable) => {
                    self.report = Some(report);
                }
                Ok(_) => self.error = Some("Audio discovery returned a mismatched executable".to_owned()),
                Err(error) => self.error = Some(error.chars().take(2048).collect()),
            }
        }
    }

    fn poll_with(
        &mut self,
        start: impl FnOnce(VerifiedFfmpeg) -> Result<Receiver<DiscoveryReply>, String>,
    ) {
        self.collect();
        if self.active.is_some() || self.report.is_some() || self.error.is_some() {
            return;
        }
        let Some(executable) = self.requested.clone() else { return };
        match start(executable.clone()) {
            Ok(receiver) => self.active = Some(ActiveDiscovery { executable, receiver, obsolete: false }),
            Err(error) => self.error = Some(error.chars().take(2048).collect()),
        }
    }

    pub fn poll(&mut self) {
        self.poll_with(|executable| {
            let (sender, receiver) = mpsc::sync_channel(1);
            thread::Builder::new().name("audio-input-discovery".to_owned()).spawn(move || {
                let result = std::panic::catch_unwind(|| discover_audio(&executable))
                    .unwrap_or_else(|_| Err("Audio discovery worker stopped unexpectedly".to_owned()));
                let _ = sender.send(result);
            }).map_err(|error| format!("Cannot start audio discovery: {error}"))?;
            Ok(receiver)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verified(filename: &str) -> VerifiedFfmpeg {
        let path = std::env::current_exe().unwrap().with_file_name(filename);
        let version = "controlled audio service fixture".to_owned();
        VerifiedFfmpeg { path, version, video_sync: crate::ffmpeg_compat::VideoSyncMode::FpsMode }
    }

    fn report(executable: VerifiedFfmpeg) -> AudioReport {
        AudioReport {
            executable, devices: Vec::new(), default_device_id: None,
            default_endpoint: None, default_error: Some("No default".to_owned()),
            warnings: Vec::new(),
        }
    }

    fn start(service: &mut AudioService) -> mpsc::SyncSender<DiscoveryReply> {
        let (sender, receiver) = mpsc::sync_channel(1);
        service.poll_with(|_| Ok(receiver));
        assert!(service.is_busy());
        sender
    }

    #[test]
    fn selection_is_nonblocking_and_only_one_worker_can_be_active() {
        let mut service = AudioService::default();
        service.select(Some(verified("first.exe")));
        assert!(!service.is_busy());
        let sender = start(&mut service);
        service.select(Some(verified("second.exe")));
        service.poll_with(|_| panic!("must drain old worker first"));
        sender.send(Ok(report(verified("first.exe")))).unwrap();
        service.collect();
        assert!(!service.is_busy());
        assert!(service.report().is_none());
        assert!(service.error().is_none());
        let _next = start(&mut service);
    }

    #[test]
    fn returning_to_original_executable_still_discards_old_inventory() {
        let first = verified("first.exe");
        let mut service = AudioService::default();
        service.select(Some(first.clone()));
        let sender = start(&mut service);
        service.select(Some(verified("second.exe")));
        service.select(Some(first.clone()));
        sender.send(Ok(report(first))).unwrap();
        service.collect();
        assert!(service.report().is_none());
        assert!(service.error().is_none());
    }

    #[test]
    fn reports_are_scoped_to_path_and_version_and_cached_until_recheck() {
        let executable = verified("first.exe");
        let mut service = AudioService::default();
        service.select(Some(executable.clone()));
        let sender = start(&mut service);
        sender.send(Ok(report(executable.clone()))).unwrap();
        service.collect();
        assert!(service.report_for(&executable).is_some());
        let mut changed = executable.clone();
        changed.version.push_str(" changed");
        assert!(service.report_for(&changed).is_none());
        service.select(Some(executable));
        service.poll_with(|_| panic!("completed inventory must remain cached"));
        service.select(Some(changed));
        assert!(service.report().is_none());
        service.select(None);
        service.poll_with(|_| panic!("unverified executable must not start discovery"));
    }

    #[test]
    fn mismatches_and_disconnections_fail_closed_without_retry_loops() {
        let mut service = AudioService::default();
        service.select(Some(verified("first.exe")));
        let sender = start(&mut service);
        sender.send(Ok(report(verified("wrong.exe")))).unwrap();
        service.collect();
        assert!(service.report().is_none());
        assert!(service.error().unwrap().contains("mismatched"));
        service.poll_with(|_| panic!("failure must await explicit recheck"));
        service.recheck();
        let sender = start(&mut service);
        drop(sender);
        service.collect();
        assert!(service.error().unwrap().contains("disconnected"));
        service.poll_with(|_| panic!("disconnection must not loop"));
    }

    #[test]
    fn recheck_during_discovery_invalidates_without_overlapping_workers() {
        let executable = verified("first.exe");
        let mut service = AudioService::default();
        service.select(Some(executable.clone()));
        let sender = start(&mut service);
        service.recheck();
        service.poll_with(|_| panic!("recheck must not overlap workers"));
        sender.send(Ok(report(executable.clone()))).unwrap();
        service.collect();
        assert!(service.report().is_none());
        let sender = start(&mut service);
        sender.send(Ok(report(executable))).unwrap();
        service.collect();
        assert!(service.report().is_some());
    }

    #[test]
    fn disabling_discovery_discards_late_results() {
        let executable = verified("first.exe");
        let mut service = AudioService::default();
        service.select(Some(executable.clone()));
        let sender = start(&mut service);
        service.select(None);
        sender.send(Ok(report(executable))).unwrap();
        service.poll_with(|_| panic!("disabled discovery must not restart"));
        assert!(service.report().is_none());
        assert!(service.error().is_none());
    }

    #[test]
    fn failures_are_bounded_cached_and_explicitly_recheckable() {
        let mut service = AudioService::default();
        service.select(Some(verified("first.exe")));
        service.poll_with(|_| Err("x".repeat(4096)));
        assert_eq!(service.error().unwrap().len(), 2048);
        service.poll_with(|_| panic!("spawn failures must not loop"));
        service.recheck();
        let sender = start(&mut service);
        sender.send(Err("é".repeat(4096))).unwrap();
        service.collect();
        assert_eq!(service.error().unwrap().chars().count(), 2048);
        assert!(service.report().is_none());
    }
}