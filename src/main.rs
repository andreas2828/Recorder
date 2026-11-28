#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use recorder::{app::RecorderApp, INITIAL_WINDOW_SIZE, MINIMUM_WINDOW_SIZE};
use eframe::egui;

fn main() -> eframe::Result {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.first().is_some_and(|argument| argument == "--prepare-portable") {
        if arguments.len() != 1 {
            eprintln!("Portable preparation accepts no paths or extra arguments");
            std::process::exit(2);
        }
        match recorder::portable::prepare_default() {
            Ok(directory) => {
                println!("Prepared portable Recorder folder: {}", directory.display());
                std::process::exit(0);
            }
            Err(error) => {
                eprintln!("Portable preparation failed: {error}");
                std::process::exit(1);
            }
        }
    }
    let options = native_options();

    eframe::run_native(
        concat!("Recorder v", env!("CARGO_PKG_VERSION")),
        options,
        Box::new(|_creation_context| Ok(Box::new(RecorderApp::new()))),
    )
}

fn native_options() -> eframe::NativeOptions {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("Generated assets/icon.png must be a valid PNG");
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(INITIAL_WINDOW_SIZE)
            .with_min_inner_size(MINIMUM_WINDOW_SIZE)
            .with_icon(icon),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_icon_is_attached_to_the_native_window_without_external_files() {
        let options = native_options();
        let icon = options.viewport.icon.as_ref().expect("Custom window icon");
        assert!(icon.width > 0 && icon.height > 0);
        assert_eq!(icon.rgba.len(), icon.width as usize * icon.height as usize * 4);
        assert_eq!(options.viewport.inner_size, Some(egui::vec2(
            INITIAL_WINDOW_SIZE[0], INITIAL_WINDOW_SIZE[1],
        )));
        assert_eq!(options.viewport.min_inner_size, Some(egui::vec2(
            MINIMUM_WINDOW_SIZE[0], MINIMUM_WINDOW_SIZE[1],
        )));
    }

    #[test]
    fn generated_windows_resource_is_an_icon_with_directory_entries() {
        let bytes = include_bytes!("../assets/icon.ico");
        assert!(bytes.len() >= 6);
        assert_eq!(&bytes[..4], &[0, 0, 1, 0]);
        let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
        assert!(count > 0);
        assert!(bytes.len() >= 6 + 16 * count);
        for entry in bytes[6..6 + 16 * count].chunks_exact(16) {
            let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            assert!(size > 0);
            assert!(offset >= 6 + 16 * count);
            assert!(offset.checked_add(size).is_some_and(|end| end <= bytes.len()));
        }
    }
}