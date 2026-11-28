use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::media::{destination_exists, TEMPORARY_PREFIX};

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

/// Owns only the exclusively created temporary file, never the original input.
pub struct TemporaryOutput {
    temporary: PathBuf,
    destination: PathBuf,
    finalized: bool,
}

impl TemporaryOutput {
    pub fn reserve(destination: &Path) -> Result<Self, String> {
        if !destination.is_absolute() {
            return Err("Output destination must be absolute".to_owned());
        }

        if destination_exists(destination)? {
            return Err(format!("Output already exists: {}", destination.display()));
        }

        let directory = destination
            .parent()
            .ok_or_else(|| "Output destination has no parent directory".to_owned())?;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();

        for _ in 0..100 {
            let sequence = NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed);
            let temporary = directory.join(format!(
                "{TEMPORARY_PREFIX}{}-{timestamp}-{sequence}.partial.mp4",
                std::process::id()
            ));

            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
            {
                Ok(file) => {
                    drop(file);
                    return Ok(Self {
                        temporary,
                        destination: destination.to_owned(),
                        finalized: false,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => {
                    return Err(format!(
                        "Cannot reserve temporary output in {}: {error}",
                        directory.display()
                    ));
                }
            }
        }

        Err("Could not reserve a unique temporary output".to_owned())
    }

    pub fn temporary_path(&self) -> &Path {
        &self.temporary
    }

    pub fn destination(&self) -> &Path {
        &self.destination
    }

    /// Call only after a successful encoder exit and after checking cancellation.
    /// This is a basic container check, not proof that every media frame decodes.
    pub fn finalize(mut self) -> Result<PathBuf, String> {
        self.validate_and_flush()?;
        move_without_replace(&self.temporary, &self.destination).map_err(|error| {
            format!("Cannot finalize {} without replacing an existing file: {error}",
                self.destination.display())
        })?;
        self.finalized = true;
        Ok(self.destination.clone())
    }

    /// Reserve a unique recording name without replacing an occupied destination.
    /// Finalization independently protects against a writer racing this reservation.
    pub fn reserve_unique(base: &Path) -> Result<Self, String> {
        for index in 1..=1000 {
            let destination = numbered_destination(base, index)?;
            match Self::reserve(&destination) {
                Ok(output) => return Ok(output),
                Err(error) => {
                    if !destination_exists(&destination)? {
                        return Err(error);
                    }
                }
            }
        }
        Err("Cannot reserve a recording name after 1000 collision checks".to_owned())
    }

    /// Preserve a completed recording even if another writer claimed its initial
    /// timestamp name. Every candidate still uses an atomic no-replace move.
    pub fn finalize_unique(mut self) -> Result<PathBuf, String> {
        self.validate_and_flush()?;
        for index in 1..=1000 {
            let destination = numbered_destination(&self.destination, index)?;
            match move_without_replace(&self.temporary, &destination) {
                Ok(()) => {
                    self.finalized = true;
                    return Ok(destination);
                }
                Err(error) => {
                    if !destination_exists(&destination)? {
                        return Err(format!("Cannot finalize recording without replacement: {error}"));
                    }
                }
            }
        }
        Err("Cannot finalize recording after 1000 occupied destination names".to_owned())
    }

    fn validate_and_flush(&self) -> Result<(), String> {
        let metadata = fs::symlink_metadata(&self.temporary)
            .map_err(|error| format!("Cannot inspect temporary output: {error}"))?;
        if !metadata.file_type().is_file() {
            return Err("Temporary output is not a regular file".to_owned());
        }
        let mut file = OpenOptions::new().read(true).write(true).open(&self.temporary)
            .map_err(|error| format!("Cannot open completed temporary output: {error}"))?;
        validate_basic_mp4(&mut file)?;
        file.sync_all().map_err(|error| format!("Cannot flush completed output: {error}"))?;
        Ok(())
    }
}

fn numbered_destination(base: &Path, index: u32) -> Result<PathBuf, String> {
    if index == 1 {
        return Ok(base.to_owned());
    }
    let mut name = base.file_stem()
        .ok_or_else(|| "Recording destination has no filename stem".to_owned())?.to_os_string();
    name.push(format!("-{index}.mp4"));
    Ok(base.with_file_name(name))
}

impl Drop for TemporaryOutput {
    fn drop(&mut self) {
        if !self.finalized {
            let _ = fs::remove_file(&self.temporary);
        }
    }
}

/// Inspect top-level MP4 boxes without reading the entire media payload.
/// FFmpeg exit success and later playback validation remain separate requirements.
pub fn validate_basic_mp4(file: &mut File) -> Result<(), String> {
    let length = file
        .metadata()
        .map_err(|error| format!("Cannot inspect MP4 size: {error}"))?
        .len();

    if length < 24 {
        return Err("Encoder output is empty or too small to be a complete MP4".to_owned());
    }

    let mut position = 0_u64;
    let mut boxes = 0_usize;
    let mut has_file_type = false;
    let mut has_movie = false;
    let mut has_media = false;

    while position < length {
        boxes += 1;
        if boxes > 100_000 {
            return Err("MP4 has an unreasonable number of top-level boxes".to_owned());
        }
        if length - position < 8 {
            return Err("MP4 ends with an incomplete box header".to_owned());
        }

        file.seek(SeekFrom::Start(position))
            .map_err(|error| format!("Cannot seek within MP4: {error}"))?;
        let mut header = [0_u8; 8];
        file.read_exact(&mut header)
            .map_err(|error| format!("Cannot read MP4 box header: {error}"))?;

        let short_size = u32::from_be_bytes(
            header[..4]
                .try_into()
                .map_err(|_| "Invalid MP4 size field".to_owned())?,
        );
        let mut header_size = 8_u64;
        let box_size = match short_size {
            0 => length - position,
            1 => {
                if length - position < 16 {
                    return Err("MP4 ends with an incomplete extended box header".to_owned());
                }
                let mut extended = [0_u8; 8];
                file.read_exact(&mut extended)
                    .map_err(|error| format!("Cannot read extended MP4 box size: {error}"))?;
                header_size = 16;
                u64::from_be_bytes(extended)
            }
            size => u64::from(size),
        };

        if box_size < header_size || box_size > length - position {
            return Err("MP4 contains a truncated or invalid top-level box".to_owned());
        }

        match &header[4..8] {
            b"ftyp" => has_file_type |= box_size >= header_size + 8,
            b"moov" => has_movie |= box_size > header_size,
            b"mdat" => has_media |= box_size > header_size,
            _ => {}
        }

        position += box_size;
    }

    if !has_file_type || !has_movie || !has_media {
        return Err(
            "MP4 is missing a file-type box, movie metadata, or nonempty media data"
                .to_owned(),
        );
    }

    Ok(())
}

#[cfg(windows)]
fn move_without_replace(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    let mut source_wide: Vec<u16> = source.as_os_str().encode_wide().collect();
    let mut destination_wide: Vec<u16> = destination.as_os_str().encode_wide().collect();
    if source_wide.contains(&0) || destination_wide.contains(&0) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "A path contains an embedded null character",
        ));
    }
    source_wide.push(0);
    destination_wide.push(0);

    // No MOVEFILE_REPLACE_EXISTING or cross-volume copying: sibling rename only.
    let succeeded =
        unsafe { MoveFileExW(source_wide.as_ptr(), destination_wide.as_ptr(), 0) };
    if succeeded == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn move_without_replace(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::hard_link(source, destination)?;
    fs::remove_file(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

    struct TestDirectory {
        root: PathBuf,
    }

    impl TestDirectory {
        fn new() -> Self {
            for _ in 0..100 {
                let number = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
                let root = std::env::temp_dir().join(format!(
                    "converter-output-tests-{}-{number}",
                    std::process::id()
                ));
                match fs::create_dir(&root) {
                    Ok(()) => return Self { root },
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("Cannot create test directory: {error}"),
                }
            }
            panic!("Cannot reserve a test directory");
        }

        fn destination(&self) -> PathBuf {
            self.root.join("holiday-Converted.mp4")
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn append_box(bytes: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
        bytes.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(payload);
    }

    /// Structurally complete top-level boxes only; deliberately not a playable video.
    fn structural_fixture() -> Vec<u8> {
        let mut bytes = Vec::new();
        append_box(&mut bytes, b"ftyp", b"isom0000");
        append_box(&mut bytes, b"moov", b"test");
        append_box(&mut bytes, b"mdat", b"test");
        bytes
    }

    fn write_fixture(temporary: &TemporaryOutput) {
        fs::write(temporary.temporary_path(), structural_fixture()).unwrap();
    }

    #[test]
    fn reservations_are_exclusive_unique_siblings() {
        let directory = TestDirectory::new();
        let first = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let second = TemporaryOutput::reserve(&directory.destination()).unwrap();

        assert_ne!(first.temporary_path(), second.temporary_path());
        assert_eq!(
            first.temporary_path().parent(),
            directory.destination().parent()
        );
        assert!(first.temporary_path().is_file());
        assert!(second.temporary_path().is_file());
        assert!(!directory.destination().exists());
    }

    #[test]
    fn dropping_an_unfinished_output_removes_only_its_temporary_file() {
        let directory = TestDirectory::new();
        let original = directory.root.join("holiday.mov");
        fs::write(&original, b"original must not change").unwrap();

        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let reserved = temporary.temporary_path().to_owned();
        fs::write(&reserved, b"incomplete encoder output").unwrap();
        drop(temporary);

        assert!(!reserved.exists());
        assert!(!directory.destination().exists());
        assert_eq!(fs::read(&original).unwrap(), b"original must not change");
    }

    #[test]
    fn an_existing_output_prevents_reservation() {
        let directory = TestDirectory::new();
        fs::write(directory.destination(), b"existing output").unwrap();
        assert!(TemporaryOutput::reserve(&directory.destination()).is_err());
        assert_eq!(
            fs::read(directory.destination()).unwrap(),
            b"existing output"
        );
    }

    #[test]
    fn a_destination_created_after_reservation_is_never_overwritten() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let reserved = temporary.temporary_path().to_owned();
        write_fixture(&temporary);
        fs::write(directory.destination(), b"another writer won").unwrap();

        assert!(temporary.finalize().is_err());
        assert_eq!(
            fs::read(directory.destination()).unwrap(),
            b"another writer won"
        );
        assert!(!reserved.exists());
    }

    #[test]
    fn completed_structural_output_moves_to_the_final_name() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let reserved = temporary.temporary_path().to_owned();
        write_fixture(&temporary);

        let destination = temporary.finalize().unwrap();
        assert_eq!(destination, directory.destination());
        assert_eq!(fs::read(&destination).unwrap(), structural_fixture());
        assert!(!reserved.exists());
    }

    #[test]
    fn empty_output_is_rejected_and_cleaned_up() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let reserved = temporary.temporary_path().to_owned();

        assert!(temporary.finalize().is_err());
        assert!(!reserved.exists());
        assert!(!directory.destination().exists());
    }

    #[test]
    fn arbitrary_bytes_are_not_finalized_as_mp4() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        fs::write(temporary.temporary_path(), vec![b'x'; 128]).unwrap();

        assert!(temporary.finalize().is_err());
        assert!(!directory.destination().exists());
    }

    #[test]
    fn truncated_mp4_box_is_rejected() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let mut bytes = structural_fixture();
        bytes.pop();
        fs::write(temporary.temporary_path(), bytes).unwrap();

        assert!(temporary.finalize().is_err());
        assert!(!directory.destination().exists());
    }

    #[test]
    fn missing_movie_metadata_is_rejected() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let mut bytes = Vec::new();
        append_box(&mut bytes, b"ftyp", b"isom0000");
        append_box(&mut bytes, b"mdat", b"encoded data");
        fs::write(temporary.temporary_path(), bytes).unwrap();

        assert!(temporary.finalize().is_err());
    }

    #[test]
    fn empty_media_data_is_rejected() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let mut bytes = Vec::new();
        append_box(&mut bytes, b"ftyp", b"isom0000");
        append_box(&mut bytes, b"moov", b"test");
        append_box(&mut bytes, b"mdat", b"");
        fs::write(temporary.temporary_path(), bytes).unwrap();

        assert!(temporary.finalize().is_err());
    }

    #[test]
    fn extended_size_boxes_are_supported() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let mut bytes = Vec::new();
        append_box(&mut bytes, b"ftyp", b"isom0000");
        append_box(&mut bytes, b"moov", b"test");
        bytes.extend_from_slice(&1_u32.to_be_bytes());
        bytes.extend_from_slice(b"mdat");
        bytes.extend_from_slice(&20_u64.to_be_bytes());
        bytes.extend_from_slice(b"test");
        fs::write(temporary.temporary_path(), bytes).unwrap();

        assert!(temporary.finalize().is_ok());
    }

    #[test]
    fn last_box_may_extend_to_end_of_file() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let mut bytes = Vec::new();
        append_box(&mut bytes, b"ftyp", b"isom0000");
        append_box(&mut bytes, b"moov", b"test");
        bytes.extend_from_slice(&0_u32.to_be_bytes());
        bytes.extend_from_slice(b"mdat");
        bytes.extend_from_slice(b"test");
        fs::write(temporary.temporary_path(), bytes).unwrap();

        assert!(temporary.finalize().is_ok());
    }

    #[test]
    fn a_trailing_partial_header_is_rejected() {
        let directory = TestDirectory::new();
        let temporary = TemporaryOutput::reserve(&directory.destination()).unwrap();
        let mut file = OpenOptions::new()
            .write(true)
            .open(temporary.temporary_path())
            .unwrap();
        file.write_all(&structural_fixture()).unwrap();
        file.write_all(b"bad").unwrap();
        drop(file);

        assert!(temporary.finalize().is_err());
    }

    #[test]
    fn unique_recording_reservation_skips_existing_names_without_modifying_them() {
        let directory = TestDirectory::new();
        let destination = directory.destination();
        fs::write(&destination, b"existing recording").unwrap();
        let output = TemporaryOutput::reserve_unique(&destination).unwrap();
        assert_ne!(output.destination(), destination);
        assert!(output.destination().file_name().unwrap().to_string_lossy().ends_with("-2.mp4"));
        assert_eq!(fs::read(&destination).unwrap(), b"existing recording");
    }

    #[test]
    fn unique_recording_finalization_preserves_a_racing_writer_and_saves_a_new_name() {
        let directory = TestDirectory::new();
        let destination = directory.destination();
        let output = TemporaryOutput::reserve_unique(&destination).unwrap();
        write_fixture(&output);
        fs::write(&destination, b"racing writer").unwrap();
        let completed = output.finalize_unique().unwrap();
        assert_ne!(completed, destination);
        assert!(completed.is_file());
        assert_eq!(fs::read(&destination).unwrap(), b"racing writer");
    }

    #[test]
    fn relative_output_destinations_are_rejected() {
        assert!(TemporaryOutput::reserve(Path::new("relative-Converted.mp4")).is_err());
    }
}