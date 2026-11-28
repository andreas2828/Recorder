pub mod app;
pub mod media;
pub mod folder_picker;
mod recording_streams;
pub mod capture;
pub mod audio;
pub mod audio_service;
#[cfg(windows)]
mod audio_windows;
#[cfg(windows)]
mod capture_windows;
pub mod ffmpeg;
pub mod ffmpeg_compat;
mod ffmpeg_download;
pub mod gpu;
pub mod recording_gpu;
pub mod process;
pub mod platform;
pub mod output;
pub mod portable;
pub mod recording_names;
pub mod recording;
pub mod settings;
pub mod ui_style;

pub const INITIAL_WINDOW_SIZE: [f32; 2] = [600.0, 640.0];
pub const MINIMUM_WINDOW_SIZE: [f32; 2] = [600.0, 640.0];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_recording_build_excludes_conversion_services() {
        assert_eq!(env!("CARGO_PKG_NAME"), "recorder");
        let library = include_str!("lib.rs").split("#[cfg(test)]").next().unwrap();
        for removed in [
            "pub mod conversion;", "pub mod jobs;", "pub mod folders;",
            "pub mod watch_folder;", "pub mod repair;", "pub mod source_preparation;",
        ] {
            assert!(!library.contains(removed), "{removed}");
        }
        let application = include_str!("app.rs").split("#[cfg(test)]").next().unwrap();
        for removed in [
            "ConversionQueue", "ConversionSettings", "handle_dropped_paths",
            "self.watch", "self.folder_scan",
        ] {
            assert!(!application.contains(removed), "{removed}");
        }
    }

    #[test]
    fn starts_compact_without_forcing_a_fixed_window_size() {
        assert_eq!(INITIAL_WINDOW_SIZE, [600.0, 640.0]);
        assert!(MINIMUM_WINDOW_SIZE[0] <= INITIAL_WINDOW_SIZE[0]);
        assert_eq!(MINIMUM_WINDOW_SIZE, [600.0, 640.0]);
    }
}