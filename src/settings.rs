use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaptureMode {
    #[default]
    FullScreen,
    Area,
    Window,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RecordingAudio {
    #[default]
    DefaultRecordingDevice,
    NoSound,
    Device,
}

impl RecordingAudio {
    pub fn label(self) -> &'static str {
        match self {
            Self::DefaultRecordingDevice => "Default recording device",
            Self::NoSound => "No sound",
            Self::Device => "Selected recording input",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RecordingFrameRate {
    #[default]
    Auto,
    Fixed(u16),
}

impl RecordingFrameRate {
    pub const ALL: [Self; 7] = [
        Self::Auto, Self::Fixed(24), Self::Fixed(25), Self::Fixed(30),
        Self::Fixed(50), Self::Fixed(60), Self::Fixed(120),
    ];

    pub fn label(self) -> String {
        match self {
            Self::Auto => "Auto - match screen refresh rate".to_owned(),
            Self::Fixed(fps) => format!("{fps} FPS"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RecordingSettings {
    pub capture_mode: CaptureMode,
    pub audio: RecordingAudio,
    pub audio_device_id: Option<String>,
    pub use_gpu: bool,
    pub frame_rate: RecordingFrameRate,
    pub show_mouse_pointer: bool,
    pub output_folder: Option<PathBuf>,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        let capture_mode = CaptureMode::FullScreen;
        let audio = RecordingAudio::DefaultRecordingDevice;
        let frame_rate = RecordingFrameRate::Auto;
        Self {
            capture_mode,
            audio,
            audio_device_id: None,
            use_gpu: true,
            frame_rate,
            show_mouse_pointer: true,
            output_folder: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_defaults_preserve_capture_audio_gpu_and_deferred_folder_behavior() {
        let settings = RecordingSettings::default();
        assert_eq!(settings.capture_mode, CaptureMode::FullScreen);
        assert_eq!(settings.audio, RecordingAudio::DefaultRecordingDevice);
        assert!(settings.audio_device_id.is_none());
        assert!(settings.use_gpu);
        assert_eq!(settings.frame_rate, RecordingFrameRate::Auto);
        assert!(settings.show_mouse_pointer);
        assert!(settings.output_folder.is_none());
    }

    #[test]
    fn manual_frame_rates_are_positive_unique_and_include_common_rates() {
        let mut rates = Vec::new();
        for choice in RecordingFrameRate::ALL {
            if let RecordingFrameRate::Fixed(fps) = choice {
                assert!(fps > 0);
                assert!(!rates.contains(&fps));
                rates.push(fps);
            }
        }
        for rate in [24, 25, 30, 50, 60, 120] { assert!(rates.contains(&rate)); }
        assert_eq!(RecordingFrameRate::Auto.label(), "Auto - match screen refresh rate");
        assert_eq!(RecordingFrameRate::Fixed(60).label(), "60 FPS");
    }

    #[test]
    fn recording_settings_clone_is_an_independent_admission_snapshot() {
        let mut settings = RecordingSettings::default();
        let snapshot = settings.clone();
        settings.audio = RecordingAudio::NoSound;
        settings.frame_rate = RecordingFrameRate::Fixed(30);
        settings.use_gpu = false;
        settings.show_mouse_pointer = false;
        settings.output_folder = Some(std::env::temp_dir());
        assert_eq!(snapshot.audio, RecordingAudio::DefaultRecordingDevice);
        assert_eq!(snapshot.frame_rate, RecordingFrameRate::Auto);
        assert!(snapshot.use_gpu);
        assert!(snapshot.show_mouse_pointer);
        assert!(snapshot.output_folder.is_none());
    }
}