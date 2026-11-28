use eframe::egui;
use std::time::Duration;

use super::RecorderApp;
use crate::capture::{
    preview_selection, CaptureRect, CaptureTarget, DesktopPreview, MonitorInfo, WindowInfo,
};
use crate::recording::{RecordingPhase, RecordingRequest};
use crate::settings::{CaptureMode, RecordingAudio, RecordingFrameRate};

pub(super) struct SelectedArea {
    monitor: MonitorInfo,
    region: CaptureRect,
}

pub(super) struct AreaPicker {
    monitor: MonitorInfo,
    texture: egui::TextureHandle,
    start: Option<[f64; 2]>,
    end: Option<[f64; 2]>,
    selection: Option<CaptureRect>,
    error: Option<String>,
}

impl AreaPicker {
    fn new(preview: DesktopPreview, ctx: &egui::Context) -> Result<Self, String> {
        let count = (preview.width as usize).checked_mul(preview.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if preview.width == 0 || preview.height == 0 || preview.width > 960 || preview.height > 600
            || count != Some(preview.rgba.len())
        {
            return Err("Invalid local preview dimensions".to_owned());
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [preview.width as usize, preview.height as usize], &preview.rgba,
        );
        let texture = ctx.load_texture("record-area-local-preview", image, egui::TextureOptions::LINEAR);
        Ok(Self { monitor: preview.monitor, texture, start: None, end: None,
            selection: None, error: None })
    }
}

fn window_label(window: &WindowInfo) -> String {
    let name = if window.title.is_empty() { &window.class_name } else { &window.title };
    format!("{name} (PID {}, window 0x{:x})", window.process_id, window.handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_controls_render_inventory_without_opening_audio_streams() {
        let path = std::env::current_exe().unwrap();
        let version = "controlled UI metadata".to_owned();
        let executable = crate::ffmpeg::VerifiedFfmpeg { path, version, video_sync: crate::ffmpeg_compat::VideoSyncMode::FpsMode };
        let id = "alt:controlled-microphone".to_owned();
        let name = "Controlled input".to_owned();
        let input_name = "controlled-microphone".to_owned();
        let report = crate::audio::AudioReport {
            executable, devices: vec![crate::audio::AudioDevice { id, name, input_name }],
            default_device_id: None, default_endpoint: None,
            default_error: Some("No default endpoint fixture".to_owned()), warnings: Vec::new(),
        };
        let mut app = RecorderApp::default();
        app.audio_inputs = crate::audio_service::AudioService::with_report(report);
        app.recording.audio = RecordingAudio::Device;
        app.recording.audio_device_id = Some("alt:controlled-microphone".to_owned());
        let ctx = egui::Context::default();
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show_record_controls(ui));
        });
        assert!(!output.shapes.is_empty());
        assert!(!app.recorder.is_active());
        assert!(!app.audio_inputs.is_busy());
        assert_eq!(app.recording.audio_device_id.as_deref(), Some("alt:controlled-microphone"));
    }
    use crate::capture::{CaptureInventory, CaptureService};

    fn monitor() -> MonitorInfo {
        MonitorInfo {
            id: "controlled monitor".to_owned(),
            bounds: CaptureRect::new(-640, 0, 0, 480).unwrap(),
            refresh_rate: Some(144),
            primary: true,
        }
    }

    #[test]
    fn elapsed_time_formats_zero_hours_and_long_sessions() {
        assert_eq!(elapsed_label(Duration::ZERO), "00:00:00");
        assert_eq!(elapsed_label(Duration::from_secs(3661)), "01:01:01");
        assert_eq!(elapsed_label(Duration::from_secs(360_001)), "100:00:01");
    }

    #[test]
    fn area_selection_rejects_a_changed_monitor_instead_of_capturing_another_region() {
        let selected = monitor();
        let mut current = selected.clone();
        current.bounds.x -= 100;
        let mut app = RecorderApp::default();
        app.recording.capture_mode = CaptureMode::Area;
        app.record_monitor = Some(selected.id.clone());
        app.record_area = Some(SelectedArea { region: selected.bounds, monitor: selected });
        app.captures = CaptureService::with_inventory(CaptureInventory {
            monitors: vec![current], ..Default::default()
        });
        assert!(app.recording_target().is_err());
    }

    #[test]
    fn a_missing_selected_window_never_falls_back_to_desktop_capture() {
        let mut app = RecorderApp::default();
        app.recording.capture_mode = CaptureMode::Window;
        app.record_window = Some(WindowInfo {
            handle: 0x1234, process_id: 42, thread_id: 24, class_name: "fixture".to_owned(),
            title: "Selected fixture".to_owned(), bounds: monitor().bounds,
            monitor_id: "controlled monitor".to_owned(), refresh_rate: Some(144),
        });
        app.captures = CaptureService::with_inventory(CaptureInventory::default());
        assert!(app.recording_target().is_err());
    }

    #[test]
    fn missing_ffmpeg_cannot_start_a_recording() {
        let app = RecorderApp::default();
        assert!(app.prepare_recording().unwrap_err().contains("Validate FFmpeg"));
        assert!(!app.recorder.is_active());
        assert!(app.recording.output_folder.is_none());
    }

    #[test]
    fn synthetic_preview_dialog_renders_without_capturing_a_desktop() {
        let ctx = egui::Context::default();
        let preview = DesktopPreview {
            monitor: monitor(), width: 2, height: 2, rgba: vec![255; 16],
        };
        let mut app = RecorderApp::default();
        app.area_picker = Some(AreaPicker::new(preview, &ctx).unwrap());
        let output = ctx.run(Default::default(), |ctx| app.show_area_picker(ctx));
        assert!(!output.shapes.is_empty());
        let invalid = DesktopPreview {
            monitor: monitor(), width: 2, height: 2, rgba: vec![255; 3],
        };
        assert!(AreaPicker::new(invalid, &ctx).is_err());
    }

    #[test]
    fn record_controls_render_with_controlled_targets_without_starting_capture() {
        let mut app = RecorderApp::default();
        app.captures = CaptureService::with_inventory(CaptureInventory {
            monitors: vec![monitor()], ..Default::default()
        });
        app.record_monitor = Some(monitor().id);
        app.recording.audio = RecordingAudio::NoSound;
        assert!(app.recording.output_folder.is_none());
        let ctx = egui::Context::default();
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show_record_controls(ui));
        });
        assert!(!output.shapes.is_empty());
        assert!(output.shapes.iter().any(|clipped| {
            if let egui::epaint::Shape::Text(text) = &clipped.shape {
                text.galley.job.text == "Default: Recordings beside Recorder (created on Record)"
            } else {
                false
            }
        }));
        assert!(app.recording.output_folder.is_none());
        assert!(!app.recorder.is_active());
        assert!(app.record_preview.poll().is_none());
    }
    #[test]
    fn pending_area_selection_blocks_recording_without_opening_a_device() {
        let ctx = egui::Context::default();
        let mut app = RecorderApp::default();
        app.area_picker = Some(AreaPicker::new(DesktopPreview {
            monitor: monitor(), width: 2, height: 2, rgba: vec![255; 16],
        }, &ctx).unwrap());
        assert!(app.prepare_recording().unwrap_err().contains("Finish area"));
        assert!(!app.recorder.is_active());
        assert!(app.recording.output_folder.is_none());
    }
}

fn elapsed_label(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{:02}:{:02}:{:02}", seconds / 3600, (seconds / 60) % 60, seconds % 60)
}

impl RecorderApp {
    pub(super) fn poll_recording_ui(&mut self, ctx: &egui::Context) {
        self.captures.poll();
        if self.captures.inventory().is_none()
            && !self.captures.is_busy() && self.captures.error().is_none()
        {
            if let Err(error) = self.captures.refresh() { self.record_error = Some(error); }
        }
        if self.record_monitor.is_none() {
            if let Some(inventory) = self.captures.inventory() {
                self.record_monitor = inventory.monitors.iter().find(|monitor| monitor.primary)
                    .or_else(|| inventory.monitors.first()).map(|monitor| monitor.id.clone());
            }
        }
        match self.record_folder_picker.poll() {
            Ok(Some(folder)) => self.recording.output_folder = Some(folder),
            Ok(None) => {}
            Err(error) => self.record_error = Some(error),
        }
        if let Some(result) = self.record_preview.poll() {
            match result {
                Ok(preview) if self.recording.capture_mode == CaptureMode::Area
                    && self.record_monitor.as_deref() == Some(preview.monitor.id.as_str()) => {
                        match AreaPicker::new(preview, ctx) {
                            Ok(picker) => self.area_picker = Some(picker),
                            Err(error) => self.record_error = Some(error),
                        }
                    }
                Ok(_) => {} // The user changed targets before the requested preview arrived.
                Err(error) => self.record_error = Some(error),
            }
        }
        if self.area_picker.as_ref().is_some_and(|picker| {
            self.recording.capture_mode != CaptureMode::Area
                || self.record_monitor.as_deref() != Some(picker.monitor.id.as_str())
        }) {
            self.area_picker = None;
        }
        let view = self.recorder.view();
        if view.phase == RecordingPhase::Failed {
            if let Some(attempt) = self.record_attempt.take() {
                if let Some(brand) = attempt.backend {
                    self.recording_gpu.reject_backend(&attempt.ffmpeg, attempt.fps, brand, &view.detail);
                }
            }
        } else if !view.phase.is_active() {
            self.record_attempt = None;
        }
        if !view.phase.is_active() {
            let executable = self.ffmpeg.verified().cloned();
            self.audio_inputs.select(executable.clone());
            let fps = self.recording_target().and_then(|target| {
                RecordingRequest::resolve_frame_rate(&target, &self.recording).map(|(fps, _)| fps)
            }).unwrap_or(0);
            self.recording_gpu.select(
                executable.filter(|_| self.recording.use_gpu), fps,
            );
            self.audio_inputs.poll();
            self.recording_gpu.poll();
        }
        if self.recorder.is_active() || self.captures.is_busy()
            || self.record_preview.is_busy() || self.record_folder_picker.is_busy()
            || self.audio_inputs.is_busy() || self.recording_gpu.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn selected_monitor(&self) -> Result<MonitorInfo, String> {
        let id = self.record_monitor.as_ref().ok_or("Select a recording monitor")?;
        self.captures.inventory().and_then(|inventory| {
            inventory.monitors.iter().find(|monitor| &monitor.id == id).cloned()
        }).ok_or_else(|| "Selected monitor is unavailable; refresh capture targets".to_owned())
    }

    fn recording_target(&self) -> Result<CaptureTarget, String> {
        match self.recording.capture_mode {
            CaptureMode::FullScreen => {
                let monitor = self.selected_monitor()?;
                Ok(CaptureTarget::Screen { region: monitor.bounds, monitor })
            }
            CaptureMode::Area => {
                let monitor = self.selected_monitor()?;
                let area = self.record_area.as_ref().ok_or("Set a recording area first")?;
                if area.monitor.id != monitor.id || area.monitor.bounds != monitor.bounds {
                    return Err("Monitor layout/selection changed; select the recording area again".to_owned());
                }
                Ok(CaptureTarget::Screen { monitor, region: area.region })
            }
            CaptureMode::Window => {
                let selected = self.record_window.as_ref().ok_or("Select a window to record")?;
                let still_listed = self.captures.inventory().is_some_and(|inventory| {
                    inventory.windows.iter().any(|window| window.handle == selected.handle
                        && window.process_id == selected.process_id && window.thread_id == selected.thread_id)
                });
                if !still_listed {
                    return Err("Selected window is unavailable; refresh and select it again".to_owned());
                }
                Ok(CaptureTarget::Window(selected.clone()))
            }
        }
    }

    fn prepare_recording(&self) -> Result<RecordingRequest, String> {

        if self.recording_gpu.is_busy() {
            return Err("Wait for encoder validation to finish before recording".to_owned());
        }
        if self.area_picker.is_some() || self.record_preview.is_busy() || self.record_folder_picker.is_busy() {
            return Err("Finish area or output-folder selection before recording".to_owned());
        }
        let ffmpeg = self.ffmpeg.verified().cloned().ok_or("Validate FFmpeg before recording")?;
        let target = self.recording_target()?;
        let (fps, _) = RecordingRequest::resolve_frame_rate(&target, &self.recording)?;
        RecordingRequest::from_resources(
            ffmpeg.clone(), target, self.recording.clone(),
            self.audio_inputs.report_for(&ffmpeg), self.recording_gpu.report_for(&ffmpeg, fps),
        )
    }

    fn show_record_targets(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.recording.capture_mode, CaptureMode::FullScreen, "Full screen");
            ui.selectable_value(&mut self.recording.capture_mode, CaptureMode::Area, "Area");
            ui.selectable_value(&mut self.recording.capture_mode, CaptureMode::Window, "Window");
            if ui.add_enabled(!self.captures.is_busy(), egui::Button::new("Refresh targets")).clicked() {
                if let Err(error) = self.captures.refresh() { self.record_error = Some(error); }
            }
        });
        if self.captures.is_busy() { ui.small("Discovering monitors and windows..."); }
        if let Some(error) = self.captures.error() { ui.colored_label(egui::Color32::RED, error); }
        let inventory = self.captures.inventory().cloned().unwrap_or_default();
        match self.recording.capture_mode {
            CaptureMode::FullScreen | CaptureMode::Area => {
                egui::ComboBox::from_id_salt("record_monitor")
                    .selected_text(self.record_monitor.as_deref().unwrap_or("Select monitor"))
                    .show_ui(ui, |ui| {
                        for monitor in &inventory.monitors {
                            let rate = monitor.refresh_rate.map(|rate| format!("{rate} Hz"))
                                .unwrap_or_else(|| "refresh unknown".to_owned());
                            let label = format!("{} - {}x{} - {rate}{}",
                                monitor.id, monitor.bounds.width, monitor.bounds.height,
                                if monitor.primary { " - primary" } else { "" });
                            ui.selectable_value(&mut self.record_monitor, Some(monitor.id.clone()), label);
                        }
                    });
                if self.recording.capture_mode == CaptureMode::Area {
                    if ui.add_enabled(!self.record_preview.is_busy(),
                        egui::Button::new("Set record area")).clicked()
                    {
                        match self.selected_monitor().and_then(|monitor| self.record_preview.request(monitor)) {
                            Ok(()) => self.record_error = None,
                            Err(error) => self.record_error = Some(error),
                        }
                    }
                    if self.record_preview.is_busy() { ui.small("Preparing requested local snapshot..."); }
                    if let Some(area) = &self.record_area {
                        ui.small(format!("Area: {},{} - {}x{} physical pixels",
                            area.region.x, area.region.y, area.region.width, area.region.height));
                    }
                } else {
                    ui.small("Full screen records only the selected monitor.");
                }
            }
            CaptureMode::Window => {
                egui::ComboBox::from_id_salt("record_window")
                    .selected_text(self.record_window.as_ref().map(window_label)
                        .unwrap_or_else(|| "Select a window".to_owned()))
                    .show_ui(ui, |ui| {
                        for window in &inventory.windows {
                            let selected = self.record_window.as_ref().is_some_and(|old| {
                                old.handle == window.handle && old.process_id == window.process_id
                            });
                            if ui.selectable_label(selected, window_label(window)).clicked() {
                                self.record_window = Some(window.clone());
                            }
                        }
                    });
                ui.small("One concrete window only. Minimize/close/resize stops capture; occlusion behavior needs native validation.");
            }
        }
        for warning in &inventory.warnings { ui.small(warning); }
    }

    pub(super) fn show_record_controls(&mut self, ui: &mut egui::Ui) {
        ui.heading("Record screen");
        let view = self.recorder.view();
        let active = view.phase.is_active();
        ui.add_enabled_ui(!active, |ui| {
            self.show_record_targets(ui);
            ui.add_space(8.0);
            ui.label("Audio input");
            let audio_report = self.audio_inputs.report().cloned();
            let audio_label = if self.recording.audio == RecordingAudio::Device {
                audio_report.as_ref().and_then(|report| report.devices.iter()
                    .find(|device| Some(&device.id) == self.recording.audio_device_id.as_ref()))
                    .map(|device| device.name.as_str()).unwrap_or("Selected input unavailable")
            } else {
                self.recording.audio.label()
            };
            egui::ComboBox::from_id_salt("recording_audio")
                .selected_text(audio_label)
                .show_ui(ui, |ui| {
                    for choice in [RecordingAudio::DefaultRecordingDevice, RecordingAudio::NoSound] {
                        ui.selectable_value(&mut self.recording.audio, choice, choice.label());
                    }
                    if let Some(report) = &audio_report {
                        for device in &report.devices {
                            let selected = self.recording.audio == RecordingAudio::Device
                                && self.recording.audio_device_id.as_ref() == Some(&device.id);
                            if ui.selectable_label(selected, &device.name).clicked() {
                                self.recording.audio = RecordingAudio::Device;
                                self.recording.audio_device_id = Some(device.id.clone());
                            }
                        }
                    }
                });
            if ui.add_enabled(!self.audio_inputs.is_busy(), egui::Button::new("Recheck audio inputs")).clicked() {
                self.audio_inputs.recheck();
            }
            if self.audio_inputs.is_busy() { ui.small("Discovering audio-input metadata..."); }
            if let Some(error) = self.audio_inputs.error() { ui.small(error); }
            if let Some(report) = &audio_report {
                if let Some(error) = &report.default_error { ui.small(error); }
                for warning in &report.warnings { ui.small(warning); }
            }
            ui.small("Only advertised recording inputs are offered. Default means the Windows capture endpoint, not computer playback audio.");
            ui.label("Frame rate");
            egui::ComboBox::from_id_salt("recording_frame_rate")
                .selected_text(self.recording.frame_rate.label())
                .show_ui(ui, |ui| {
                    for choice in RecordingFrameRate::ALL {
                        ui.selectable_value(&mut self.recording.frame_rate, choice, choice.label());
                    }
                });
            ui.checkbox(&mut self.recording.show_mouse_pointer, "Show mouse pointer");
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.recording.use_gpu, "Use GPU for recording");
                if ui.add_enabled(!self.recording_gpu.is_busy(), egui::Button::new("Recheck recording GPU")).clicked() {
                    self.recording_gpu.recheck();
                }
            });
            ui.small(self.recording_gpu.summary());
            ui.horizontal_wrapped(|ui| {
                ui.label("Save recordings to:");
                ui.label(self.recording.output_folder.as_ref().map(|folder| folder.display().to_string())
                    .unwrap_or_else(|| "Default: Recordings beside Recorder (created on Record)".to_owned()));
                if ui.add_enabled(!self.record_folder_picker.is_busy(), egui::Button::new("Browse")).clicked() {
                    if let Err(error) = self.record_folder_picker.browse() { self.record_error = Some(error); }
                }
            });
            ui.small("Filename: Recording-[WindowName-]YYYY-MM-DD-HHMMSS.mp4; collisions get a suffix.");
        });
        let preparation = self.prepare_recording();
        ui.horizontal(|ui| {
            if ui.add_enabled(!active && preparation.is_ok(), egui::Button::new("Record")).clicked() {
                if let Ok(request) = preparation.clone() {
                    self.record_error = self.recorder.start(request.clone()).err();
                    if self.record_error.is_none() {
                        self.record_attempt = Some(request);
                    }
                    ui.ctx().request_repaint();
                }
            }
            if ui.add_enabled(active && view.phase != RecordingPhase::Stopping,
                egui::Button::new("Stop")).clicked()
            {
                self.recorder.stop();
                ui.ctx().request_repaint();
            }
            ui.label(format!("Elapsed: {}", elapsed_label(view.elapsed)));
        });
        if !active {
            if let Err(reason) = preparation { ui.small(reason); }
        }
        ui.small("Recording CPU: libx264 fast/CRF 23. Requested audio: AAC 128 kb/s, 48 kHz. Failed live capture is never silently restarted.");
        if view.phase == RecordingPhase::Failed {
            ui.colored_label(egui::Color32::RED, &view.detail);
        } else {
            ui.label(if view.detail.is_empty() { "Idle" } else { &view.detail });
        }
        if let Some(reason) = &view.stop_reason { ui.small(format!("Capture stopped: {reason}")); }
        if let Some(output) = &view.output { ui.label(format!("Saved: {}", output.display())); }
        if let Some(error) = &self.record_error { ui.colored_label(egui::Color32::RED, error); }
        if !view.diagnostics.is_empty() {
            ui.collapsing("Recording diagnostics", |ui| { ui.monospace(&view.diagnostics); });
        }
    }

    pub(super) fn show_area_picker(&mut self, ctx: &egui::Context) {
        let Some(picker) = &mut self.area_picker else { return };
        let mut open = true;
        let mut commit = false;
        let mut cancel = false;
        egui::Window::new("Select recording area").id(egui::Id::new("record_area_selection"))
            .open(&mut open).collapsible(false).resizable(true).default_width(740.0)
            .show(ctx, |ui| {
                ui.label("Static local monitor snapshot. Drag a rectangle, then Use area.");
                let [width, height] = picker.texture.size();
                let scale = (ui.available_width() / width as f32).min(520.0 / height as f32).min(1.0);
                let size = egui::vec2(width as f32 * scale, height as f32 * scale);
                let response = ui.add(egui::Image::new((picker.texture.id(), size))
                    .sense(egui::Sense::click_and_drag()));
                let normalized = |position: egui::Pos2| [
                    f64::from((position.x - response.rect.left()) / response.rect.width()),
                    f64::from((position.y - response.rect.top()) / response.rect.height()),
                ];
                if response.drag_started() {
                    picker.start = ui.input(|input| input.pointer.press_origin())
                        .or_else(|| response.interact_pointer_pos()).map(normalized);
                    picker.end = picker.start;
                }
                if response.dragged() || response.drag_stopped() {
                    if let Some(position) = response.interact_pointer_pos() {
                        picker.end = Some(normalized(position));
                    }
                    if let (Some(start), Some(end)) = (picker.start, picker.end) {
                        match preview_selection(picker.monitor.bounds, start, end) {
                            Ok(region) => { picker.selection = Some(region); picker.error = None; }
                            Err(error) => { picker.selection = None; picker.error = Some(error); }
                        }
                    }
                }
                if let (Some(start), Some(end)) = (picker.start, picker.end) {
                    let point = |position: [f64; 2]| egui::pos2(
                        response.rect.left() + position[0].clamp(0.0, 1.0) as f32 * response.rect.width(),
                        response.rect.top() + position[1].clamp(0.0, 1.0) as f32 * response.rect.height(),
                    );
                    let rectangle = egui::Rect::from_two_pos(point(start), point(end));
                    let corners = [rectangle.left_top(), rectangle.right_top(),
                        rectangle.right_bottom(), rectangle.left_bottom()];
                    for index in 0..4 {
                        ui.painter().line_segment([corners[index], corners[(index + 1) % 4]],
                            egui::Stroke::new(2.0, egui::Color32::YELLOW));
                    }
                }
                if let Some(region) = picker.selection {
                    ui.label(format!("{}x{} pixels at {},{}", region.width, region.height, region.x, region.y));
                }
                if let Some(error) = &picker.error { ui.colored_label(egui::Color32::RED, error); }
                ui.horizontal(|ui| {
                    commit = ui.add_enabled(picker.selection.is_some(), egui::Button::new("Use area")).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if commit {
            if let Some(region) = picker.selection {
                self.record_area = Some(SelectedArea { monitor: picker.monitor.clone(), region });
                self.record_error = None;
            }
        }
        if commit || cancel || !open { self.area_picker = None; }
    }
}