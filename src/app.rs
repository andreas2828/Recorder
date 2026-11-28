use eframe::egui;

#[path = "record_ui.rs"]
mod record_ui;

#[path = "recording_resize_notice.rs"]
mod recording_resize_notice;

use crate::ffmpeg::FfmpegService;
use crate::folder_picker::FolderPicker;
use crate::settings::RecordingSettings;

#[derive(Default)]
pub struct RecorderApp {
    recording: RecordingSettings,
    ffmpeg: FfmpegService,
    captures: crate::capture::CaptureService,
    record_preview: crate::capture::PreviewService,
    record_monitor: Option<String>,
    record_window: Option<crate::capture::WindowInfo>,
    record_area: Option<record_ui::SelectedArea>,
    area_picker: Option<record_ui::AreaPicker>,
    record_folder_picker: FolderPicker,
    recorder: crate::recording::RecordingService,
    audio_inputs: crate::audio_service::AudioService,
    recording_gpu: crate::recording_gpu::RecordingGpuService,
    record_attempt: Option<crate::recording::RecordingRequest>,
    record_error: Option<String>,
    recording_resize_notice: recording_resize_notice::RecordingResizeNotice,
}

impl RecorderApp {
    pub fn new() -> Self {
        let mut app = Self::default();
        app.ffmpeg.discover();
        app
    }

    fn show(&mut self, ctx: &egui::Context) {
        crate::ui_style::apply_text_size_floor(ctx);
        self.ffmpeg.poll();
        if self.ffmpeg.take_downloaded() {
            self.audio_inputs = crate::audio_service::AudioService::default();
            self.recording_gpu = crate::recording_gpu::RecordingGpuService::default();
        }
        self.poll_recording_ui(ctx);
        egui::TopBottomPanel::top("recorder_header").show(ctx, |ui| {
            ui.heading("Recorder");
            ui.separator();
            self.show_ffmpeg(ui);
            ui.add_space(4.0);
        });
        egui::TopBottomPanel::bottom("application_status").show(ctx, |ui| {
            ui.small(if self.recorder.is_active() {
                "Recording active; use Stop to finalize the MP4."
            } else {
                "Local screen recording; capture requires a validated FFmpeg."
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.spacing_mut().scroll.floating = false;
            egui::ScrollArea::vertical()
                .id_salt("recording_scroll")
                .show(ui, |ui| self.show_record_controls(ui));
        });
        self.show_area_picker(ctx);
        if self.ffmpeg.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn show_ffmpeg(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("FFmpeg");
            if self.ffmpeg.is_busy() {
                ui.label(if self.ffmpeg.is_downloading() { "DOWNLOADING" } else { "CHECKING" });
                ui.spinner();
            } else if self.ffmpeg.verified().is_some() {
                ui.colored_label(egui::Color32::GREEN, "FOUND");
            } else {
                ui.colored_label(egui::Color32::RED, "NOT FOUND");
            }
            let busy = self.ffmpeg.is_busy();
            if ui.add_enabled(!busy, egui::Button::new("Browse")).clicked() {
                self.ffmpeg.browse();
            }
            let can_download = !busy && cfg!(all(windows, target_arch = "x86_64"))
                && !self.recorder.is_active() && self.record_attempt.is_none()
                && !self.recording_gpu.is_busy() && !self.audio_inputs.is_busy();
            if ui.add_enabled(can_download, egui::Button::new("Download"))
                .on_hover_text("Explicitly download and validate FFmpeg beside Recorder. Existing install, rollback, bounded sharing retries, and owned cleanup safeguards remain. Available when recording and discovery are idle.")
                .clicked()
            {
                self.ffmpeg.download();
            }
            if ui.add_enabled(!busy, egui::Button::new("Recheck")).clicked() {
                self.ffmpeg.discover();
                self.recording_gpu.recheck();
                self.audio_inputs.recheck();
            }
        });
        if let Some(status) = self.ffmpeg.download_status().filter(|_| self.ffmpeg.is_downloading()) {
            ui.add(egui::Label::new(status).wrap());
        }
        if let Some(error) = self.ffmpeg.error() {
            ui.add(egui::Label::new(egui::RichText::new(error).color(egui::Color32::RED)).wrap());
        }
        if let Some(executable) = self.ffmpeg.verified() {
            ui.collapsing("FFmpeg details", |ui| {
                ui.add(egui::Label::new(executable.path.display().to_string()).wrap().selectable(true));
                ui.add(egui::Label::new(&executable.version).wrap().selectable(true));
            });
        }
    }
}

impl eframe::App for RecorderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.show(ctx);
        self.recording_resize_notice.observe(&self.recorder.view());
        self.recording_resize_notice.show(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_ffmpeg_header_does_not_start_discovery_or_capture() {
        let ctx = egui::Context::default();
        let mut app = idle_app();
        let path = std::env::current_exe().unwrap();
        let version = "controlled header proof, not an executable probe".to_owned();
        let video_sync = crate::ffmpeg_compat::VideoSyncMode::FpsMode;
        let executable = crate::ffmpeg::VerifiedFfmpeg { path, version, video_sync };
        app.ffmpeg = FfmpegService::with_verified(executable);
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show_ffmpeg(ui));
        });
        assert!(output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::epaint::Shape::Text(text)
                if text.galley.job.text == "FOUND")
        }));
        assert!(!app.ffmpeg.is_busy());
        assert!(!app.audio_inputs.is_busy());
        assert!(!app.recording_gpu.is_busy());
        assert!(!app.recorder.is_active());
        assert!(app.recording.output_folder.is_none());
    }

    fn idle_app() -> RecorderApp {
        let mut app = RecorderApp::default();
        app.captures = crate::capture::CaptureService::with_inventory(Default::default());
        app
    }

    #[test]
    fn standalone_surface_has_recording_controls_and_no_conversion_navigation() {
        let ctx = egui::Context::default();
        let mut app = idle_app();
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO, egui::vec2(700.0, 1000.0),
        ));
        let output = ctx.run(input, |ctx| app.show(ctx));
        let labels: Vec<_> = output.shapes.iter().filter_map(|shape| {
            if let egui::epaint::Shape::Text(text) = &shape.shape {
                Some(text.galley.job.text.as_str())
            } else {
                None
            }
        }).collect();
        for expected in ["Recorder", "Record screen", "Full screen", "Audio input", "Frame rate"] {
            assert!(labels.contains(&expected), "Missing {expected}: {labels:?}");
        }
        for removed in ["Convert", "Batch convert", "Output format", "Output resolution", "Repair",
            "Conversion GPU diagnostics", "Copy log", "Monitor folder"] {
            assert!(!labels.iter().any(|label| label.contains(removed)), "{removed}");
        }
        assert!(!app.recorder.is_active());
        assert!(app.recording.output_folder.is_none());
    }

    #[test]
    fn minimum_window_renders_without_starting_recording_or_creating_a_folder() {
        let ctx = egui::Context::default();
        let mut app = idle_app();
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(crate::MINIMUM_WINDOW_SIZE[0], crate::MINIMUM_WINDOW_SIZE[1]),
        ));
        let output = ctx.run(input, |ctx| app.show(ctx));
        assert!(!output.shapes.is_empty());
        assert!(!app.recorder.is_active());
        assert!(app.recording.output_folder.is_none());
        assert!(app.record_attempt.is_none());
    }

    #[test]
    fn dropping_a_video_cannot_start_a_conversion_or_stop_an_active_recording() {
        let ctx = egui::Context::default();
        let mut app = idle_app();
        app.recorder = crate::recording::RecordingService::test_active();
        let mut dropped = egui::DroppedFile::default();
        dropped.path = Some(std::env::temp_dir().join("not-a-recording-request.mov"));
        let mut input = egui::RawInput::default();
        input.dropped_files.push(dropped);
        let _ = ctx.run(input, |ctx| app.show(ctx));
        assert!(app.recorder.is_active());
        assert!(app.record_attempt.is_none());
        assert!(app.recording.output_folder.is_none());
    }
}