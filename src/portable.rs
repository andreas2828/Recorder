use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

struct OwnedStage {
    directory: PathBuf,
    files: Vec<PathBuf>,
    complete: bool,
}

impl Drop for OwnedStage {
    fn drop(&mut self) {
        if !self.complete {
            // Never recursively remove a folder that could contain another writer's files.
            for file in &self.files {
                let _ = fs::remove_file(file);
            }
            let _ = fs::remove_dir(&self.directory);
        }
    }
}

fn plain_directory(directory: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(directory)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(io::Error::other("Portable output parent must be an ordinary directory"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::other("Portable output parent must not be a reparse point"));
        }
    }
    Ok(())
}

fn executable_signature(executable: &Path) -> io::Result<()> {
    let mut file = File::open(executable)?;
    let length = file.metadata()?.len();
    if length < 88 {
        return Err(io::Error::other("Recorder source lacks a Windows PE signature"));
    }
    let mut dos = [0_u8; 64];
    file.read_exact(&mut dos)?;
    if &dos[..2] != b"MZ" {
        return Err(io::Error::other("Recorder source lacks a Windows DOS signature"));
    }
    let offset = u64::from(u32::from_le_bytes(dos[60..64].try_into().unwrap()));
    if offset < 64 || offset > length.saturating_sub(24) {
        return Err(io::Error::other("Recorder source has an out-of-bounds PE header"));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut signature = [0_u8; 4];
    file.read_exact(&mut signature)?;
    if signature != *b"PE\0\0" {
        return Err(io::Error::other("Recorder source lacks a PE header"));
    }
    // Signature sanity only, not a substitute for native loader acceptance.
    Ok(())
}

fn equal_files(first: &Path, second: &Path) -> io::Result<bool> {
    let mut first = File::open(first)?;
    let mut second = File::open(second)?;
    if first.metadata()?.len() != second.metadata()?.len() {
        return Ok(false);
    }
    let mut left = [0_u8; 8192];
    let mut right = [0_u8; 8192];
    loop {
        let count = first.read(&mut left)?;
        if count == 0 {
            return Ok(true);
        }
        second.read_exact(&mut right[..count])?;
        if left[..count] != right[..count] {
            return Ok(false);
        }
    }
}

impl OwnedStage {
    fn create(parent: &Path, version: &str) -> io::Result<Self> {
        plain_directory(parent)?;
        if version.is_empty() || version.len() > 64
            || !version.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(&byte)) {
            return Err(io::Error::other("Invalid bounded package version"));
        }
        for index in 0..1000 {
            let suffix = if index == 0 { String::new() } else { format!("-{}", index + 1) };
            let directory = parent.join(format!("Recorder-v{version}{suffix}"));
            match fs::create_dir(&directory) {
                Ok(()) => return Ok(Self { directory, files: Vec::new(), complete: false }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("Portable folder collision limit reached"))
    }

    fn create_file(&mut self, filename: &str) -> io::Result<File> {
        let destination = self.directory.join(filename);
        let file = OpenOptions::new().write(true).create_new(true).open(&destination)?;
        self.files.push(destination);
        Ok(file)
    }

    fn copy(&mut self, source: &Path, filename: &str) -> io::Result<u64> {
        let mut input = File::open(source)?;
        if !input.metadata()?.is_file() {
            return Err(io::Error::other("Package source must be a regular file"));
        }
        let mut output = self.create_file(filename)?;
        let bytes = io::copy(&mut input, &mut output)?;
        output.flush()?;
        output.sync_all()?;
        drop(output);
        if !equal_files(source, &self.directory.join(filename))? {
            return Err(io::Error::other("Package source changed or its copied bytes did not match"));
        }
        Ok(bytes)
    }
}

/// Stages only Recorder and its own documentation. FFmpeg is never bundled or run.
pub fn stage_portable(executable: &Path, readme: &Path, acceptance: &Path,
    parent: &Path, version: &str) -> io::Result<PathBuf> {
    executable_signature(executable)?;
    let mut stage = OwnedStage::create(parent, version)?;
    let executable_bytes = stage.copy(executable, "Recorder.exe")?;
    let readme_bytes = stage.copy(readme, "README.md")?;
    let acceptance_bytes = stage.copy(acceptance, "ACCEPTANCE.md")?;
    let mut manifest = stage.create_file("MANIFEST.txt")?;
    writeln!(manifest, "Recorder version: {version}")?;
    writeln!(manifest, "Target: {}-{}", std::env::consts::ARCH, std::env::consts::OS)?;
    writeln!(manifest, "Recorder.exe: {executable_bytes} bytes")?;
    writeln!(manifest, "README.md: {readme_bytes} bytes")?;
    writeln!(manifest, "ACCEPTANCE.md: {acceptance_bytes} bytes")?;
    writeln!(manifest, "FFmpeg: EXTERNAL; not bundled, installed, downloaded, or executed")?;
    writeln!(manifest, "Copies verified byte-for-byte; this manifest is not a signature or checksum")?;
    writeln!(manifest, "Native relocated-folder and physical-device acceptance remain pending")?;
    manifest.flush()?;
    manifest.sync_all()?;
    drop(manifest);
    stage.complete = true;
    Ok(stage.directory.clone())
}

const PORTABLE_TEST_OUTPUT_ENV: &str = "RECORDER_PORTABLE_TEST_OUTPUT";

fn resolve_output_parent(root: &Path, test_parent: Option<&Path>) -> Result<PathBuf, String> {
    let Some(parent) = test_parent else {
        return Ok(root.join("dist"));
    };
    if !parent.is_absolute() {
        return Err("Portable test output must be an absolute existing temporary fixture".to_owned());
    }
    plain_directory(parent).map_err(|error| format!("Invalid portable test output: {error}"))?;
    let parent = parent.canonicalize().map_err(|error| error.to_string())?;
    let temporary = std::env::temp_dir().canonicalize().map_err(|error| error.to_string())?;
    let fixture_name = parent.file_name().and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("recorder-package-"));
    if parent.parent() != Some(temporary.as_path()) || !fixture_name {
        return Err("Portable test output must be a namespaced fixture directly under the system temporary directory".to_owned());
    }
    Ok(parent)
}

/// Explicit portable preparation; smoke tests supply a confined per-child output override.
pub fn prepare_default() -> Result<PathBuf, String> {
    if !cfg!(windows) || cfg!(debug_assertions) {
        return Err("Portable preparation requires a Windows release build".to_owned());
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let test_parent = std::env::var_os(PORTABLE_TEST_OUTPUT_ENV).map(PathBuf::from);
    let parent = resolve_output_parent(&root, test_parent.as_deref())?;
    match fs::create_dir(&parent) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(format!("Cannot prepare portable output parent: {error}")),
    }
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    stage_portable(&executable, &root.join("docs/README.md"), &root.join("docs/ACCEPTANCE.md"),
        &parent, env!("CARGO_PKG_VERSION")).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn built_release_prepares_a_real_portable_folder_without_opening_the_gui() {
        use std::collections::HashSet;
        use std::process::Command;
        use std::time::Duration;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let test_executable = std::env::current_exe().unwrap();
        let profile = test_executable.parent().and_then(Path::parent)
            .expect("Cargo test executable must be under a profile/deps directory");
        let target = profile.parent().expect("Cargo profile must have a target directory");
        let executable = target.join("thin-release").join("recorder.exe");
        assert!(executable.is_file(),
            "Build the ThinLTO application before the final Windows release/portable smoke");
        let fixture = Fixture::new();
        let parent = fixture.0.clone();
        let names = |parent: &Path| -> HashSet<std::ffi::OsString> {
            if !parent.exists() { return HashSet::new(); }
            fs::read_dir(parent).unwrap().map(|entry| entry.unwrap().file_name()).collect()
        };
        let before = names(&parent);
        let mut command = Command::new(&executable);
        command.arg("--prepare-portable").env(PORTABLE_TEST_OUTPUT_ENV, &parent);
        let result = crate::process::run_bounded(command, Duration::from_secs(30)).unwrap();
        assert!(result.status.success(), "Portable release mode failed: {}", result.stderr.text);
        let after = names(&parent);
        let created: Vec<_> = after.difference(&before).collect();
        assert_eq!(created.len(), 1, "One exclusively created portable folder is required");
        let package = parent.join(created[0]);
        assert!(equal_files(&executable, &package.join("Recorder.exe")).unwrap());
        assert!(equal_files(&root.join("docs/README.md"), &package.join("README.md")).unwrap());
        assert!(equal_files(&root.join("docs/ACCEPTANCE.md"), &package.join("ACCEPTANCE.md")).unwrap());
        assert!(!package.join("ffmpeg.exe").exists());
        assert_eq!(fs::read_dir(&package).unwrap().count(), 4);
        let manifest = fs::read_to_string(package.join("MANIFEST.txt")).unwrap();
        assert!(manifest.contains(&format!("Recorder version: {}", env!("CARGO_PKG_VERSION"))),
            "Rebuild the ThinLTO executable after a version change before release smoke");
        assert!(manifest.contains("FFmpeg: EXTERNAL"));
        drop(fixture);
        assert!(!parent.exists(), "The portable smoke must remove its own temporary artifacts");
    }
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let directory = std::env::temp_dir().join(format!("recorder-package-{}-{}",
                std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&directory).unwrap();
            Self(directory)
        }

        fn source(&self) -> PathBuf {
            let mut bytes = vec![0_u8; 256];
            bytes[..2].copy_from_slice(b"MZ");
            bytes[60..64].copy_from_slice(&64_u32.to_le_bytes());
            bytes[64..68].copy_from_slice(b"PE\0\0");
            let source = self.0.join("source.exe");
            fs::write(&source, bytes).unwrap();
            source
        }

        fn text(&self, filename: &str) -> PathBuf {
            let file = self.0.join(filename);
            fs::write(&file, "Controlled packaging fixture, not runtime acceptance").unwrap();
            file
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                let message = format!("Owned Recorder package fixture cleanup failed at {}: {error}", self.0.display());
                if std::thread::panicking() {
                    eprintln!("{message}");
                } else {
                    panic!("{message}");
                }
            }
        }
    }

    #[test]
    fn temporary_output_override_preserves_the_explicit_release_destination() {
        let root = Fixture::new();
        let scratch = Fixture::new();
        assert_eq!(resolve_output_parent(&root.0, None).unwrap(), root.0.join("dist"));
        assert_eq!(
            resolve_output_parent(&root.0, Some(&scratch.0)).unwrap(),
            scratch.0.canonicalize().unwrap(),
        );
        assert!(!root.0.join("dist").exists());
    }

    #[test]
    fn temporary_output_override_rejects_unconfined_or_invalid_directories() {
        let fixture = Fixture::new();
        assert!(resolve_output_parent(&fixture.0, Some(Path::new("relative-output"))).is_err());
        assert!(resolve_output_parent(&fixture.0, Some(&std::env::temp_dir())).is_err());
        let nested = fixture.0.join("recorder-package-nested");
        fs::create_dir(&nested).unwrap();
        assert!(resolve_output_parent(&fixture.0, Some(&nested)).is_err());
        let file = fixture.text("not-a-directory");
        assert!(resolve_output_parent(&fixture.0, Some(&file)).is_err());
    }

    #[test]
    fn stages_verified_copies_without_touching_sources_or_bundling_ffmpeg() {
        let fixture = Fixture::new();
        let executable = fixture.source();
        let readme = fixture.text("usage.md");
        let acceptance = fixture.text("review.md");
        let before = fs::read(&executable).unwrap();
        let package = stage_portable(&executable, &readme, &acceptance, &fixture.0, "0.1.1").unwrap();
        assert_eq!(fs::read(package.join("Recorder.exe")).unwrap(), before);
        assert_eq!(fs::read(&executable).unwrap(), before);
        assert!(equal_files(&readme, &package.join("README.md")).unwrap());
        assert!(equal_files(&acceptance, &package.join("ACCEPTANCE.md")).unwrap());
        assert!(!package.join("ffmpeg.exe").exists());
        assert_eq!(fs::read_dir(&package).unwrap().count(), 4);
        assert!(fs::read_to_string(package.join("MANIFEST.txt")).unwrap().contains("not bundled"));
    }

    #[test]
    fn repeat_preparation_preserves_existing_package_and_uses_a_new_folder() {
        let fixture = Fixture::new();
        let executable = fixture.source();
        let text = fixture.text("readme.md");
        let first = stage_portable(&executable, &text, &text, &fixture.0, "1").unwrap();
        fs::write(first.join("user-file.txt"), "preserve me").unwrap();
        let second = stage_portable(&executable, &text, &text, &fixture.0, "1").unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read_to_string(first.join("user-file.txt")).unwrap(), "preserve me");
        assert!(second.file_name().unwrap().to_string_lossy().ends_with("-2"));
    }

    #[test]
    fn missing_document_cleans_only_this_attempt_and_preserves_sources() {
        let fixture = Fixture::new();
        let executable = fixture.source();
        let text = fixture.text("readme.md");
        assert!(stage_portable(&executable, &text, &fixture.0.join("missing.md"),
            &fixture.0, "1").is_err());
        assert!(!fixture.0.join("Recorder-v1").exists());
        assert!(executable.is_file());
        assert!(text.is_file());
    }

    #[test]
    fn invalid_executables_and_versions_are_rejected_without_partial_packages() {
        let fixture = Fixture::new();
        let invalid = fixture.text("not-an-executable.exe");
        let text = fixture.text("readme.md");
        assert!(stage_portable(&invalid, &text, &text, &fixture.0, "1").is_err());
        let executable = fixture.source();
        for version in ["", "../escape", "one/two", "bad:version"] {
            assert!(stage_portable(&executable, &text, &text, &fixture.0, version).is_err());
        }
        let mut bytes = fs::read(&executable).unwrap();
        bytes[60..64].copy_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&executable, bytes).unwrap();
        assert!(stage_portable(&executable, &text, &text, &fixture.0, "1").is_err());
        assert!(!fixture.0.join("Recorder-v1").exists());
    }

    #[test]
    fn cleanup_does_not_recursively_delete_another_writers_unowned_file() {
        let fixture = Fixture::new();
        let mut stage = OwnedStage::create(&fixture.0, "1").unwrap();
        stage.create_file("owned.txt").unwrap().write_all(b"owned").unwrap();
        fs::write(stage.directory.join("unowned.txt"), "keep").unwrap();
        let directory = stage.directory.clone();
        drop(stage);
        assert!(!directory.join("owned.txt").exists());
        assert_eq!(fs::read_to_string(directory.join("unowned.txt")).unwrap(), "keep");
    }

    #[test]
    fn output_parent_must_exist_and_be_a_directory() {
        let fixture = Fixture::new();
        let executable = fixture.source();
        let text = fixture.text("readme.md");
        assert!(stage_portable(&executable, &text, &text, &text, "1").is_err());
        assert!(stage_portable(&executable, &text, &text, &fixture.0.join("missing"), "1").is_err());
    }

    #[test]
    fn byte_comparison_detects_changed_content_or_lengths() {
        let fixture = Fixture::new();
        let first = fixture.text("first");
        let second = fixture.text("second");
        assert!(equal_files(&first, &second).unwrap());
        fs::write(&second, b"different").unwrap();
        assert!(!equal_files(&first, &second).unwrap());
    }

    #[test]
    fn checked_in_usage_and_acceptance_documents_are_present_and_distinguish_evidence() {
        let readme = include_str!("../docs/README.md");
        let acceptance = include_str!("../docs/ACCEPTANCE.md");
        assert!(readme.contains("ffmpeg.exe"));
        assert!(readme.contains("No sound"));
        assert!(acceptance.contains("physical"));
        assert!(acceptance.contains("pending"));
    }
}