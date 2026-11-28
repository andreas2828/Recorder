use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use reqwest::blocking::{Client, Response};
use reqwest::{redirect, Url};
use sha2::{Digest, Sha256};

use crate::ffmpeg::{validate_executable, VerifiedFfmpeg};

const ASSET: &str = "ffmpeg-master-latest-win64-gpl.zip";
const RELEASE: &str =
    "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest";
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;
const MAX_EXE: u64 = 512 * 1024 * 1024;
const MAX_MANIFEST: u64 = 128 * 1024;
const MAX_ENTRIES: usize = 4096;
static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

fn allowed_url(url: &Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty()
        || url.password().is_some() || url.port_or_known_default() != Some(443)
    {
        return false;
    }
    match url.host_str() {
        Some("github.com") => [
            "/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/",
            "/BtbN/FFmpeg-Builds/releases/download/latest/",
        ].iter().any(|prefix| url.path().strip_prefix(prefix)
            .is_some_and(|name| name == ASSET || name == "checksums.sha256")),
        Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com") => true,
        _ => false,
    }
}

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("Recorder/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                attempt.error("Too many FFmpeg download redirects")
            } else if allowed_url(attempt.url()) {
                attempt.follow()
            } else {
                attempt.error("FFmpeg redirect left the allowed HTTPS release hosts")
            }
        }))
        .build().map_err(|error| format!("Cannot initialize secure FFmpeg download: {error}"))
}

fn response(client: &Client, name: &str, timeout: Duration) -> Result<Response, String> {
    let response = client.get(format!("{RELEASE}/{name}")).timeout(timeout)
        .send().and_then(|response| response.error_for_status())
        .map_err(|error| format!("Cannot download FFmpeg {name}: {error}"))?;
    if !allowed_url(response.url()) {
        return Err("Unexpected FFmpeg download location".to_owned());
    }
    Ok(response)
}

fn parse_checksum(text: &str) -> Result<String, String> {
    let mut found = None;
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let Some(hash) = fields.next() else { continue };
        let Some(name) = fields.next() else { continue };
        if name.trim_start_matches('*') != ASSET {
            continue;
        }
        if fields.next().is_some() || hash.len() != 64
            || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) || found.is_some()
        {
            return Err("Invalid or duplicate FFmpeg release checksum entry".to_owned());
        }
        found = Some(hash.to_ascii_lowercase());
    }
    found.ok_or_else(|| format!("Release checksums do not contain {ASSET}"))
}

fn fetch_checksum(client: &Client) -> Result<String, String> {
    let input = response(client, "checksums.sha256", Duration::from_secs(30))?;
    let mut bytes = Vec::new();
    input.take(MAX_MANIFEST + 1).read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err("FFmpeg checksum manifest exceeds the safety limit".to_owned());
    }
    parse_checksum(std::str::from_utf8(&bytes)
        .map_err(|_| "FFmpeg checksums are not UTF-8 text".to_owned())?)
}

fn copy_bounded(
    mut input: impl Read, mut output: impl Write, limit: u64,
    mut progress: impl FnMut(u64),
) -> Result<u64, String> {
    let mut copied = 0u64;
    let mut buffer = [0u8; 65536];
    loop {
        let count = input.read(&mut buffer).map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        if count as u64 > limit.saturating_sub(copied) {
            return Err("Transfer exceeds the size safety limit".to_owned());
        }
        output.write_all(&buffer[..count]).map_err(|error| error.to_string())?;
        copied += count as u64;
        progress(copied);
    }
    Ok(copied)
}

fn fetch_archive(client: &Client, path: &Path, progress: &impl Fn(&str)) -> Result<(), String> {
    let input = response(client, ASSET, Duration::from_secs(600))?;
    let length = input.content_length();
    if length.is_some_and(|length| length == 0 || length > MAX_ARCHIVE) {
        return Err("Unsupported FFmpeg archive download size".to_owned());
    }
    let mut output = OpenOptions::new().write(true).create_new(true).open(path)
        .map_err(|error| format!("Cannot create staged download: {error}"))?;
    let received = copy_bounded(input, &mut output, MAX_ARCHIVE, |bytes| {
        let mib = bytes as f64 / 1048576.0;
        progress(&match length {
            Some(total) => format!("Downloading FFmpeg: {mib:.1} / {:.1} MiB",
                total as f64 / 1048576.0),
            None => format!("Downloading FFmpeg: {mib:.1} MiB"),
        });
    }).map_err(|error| format!("FFmpeg download failed: {error}"))?;
    if received == 0 || length.is_some_and(|length| length != received) {
        return Err("Incomplete FFmpeg download; current executable was not changed".to_owned());
    }
    output.sync_all().map_err(|error| error.to_string())
}

fn digest_file(path: &Path) -> Result<String, String> {
    let mut input = File::open(path).map_err(|error| error.to_string())?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 65536];
    let mut total = 0u64;
    loop {
        let count = input.read(&mut buffer).map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > MAX_ARCHIVE {
            return Err("FFmpeg archive exceeds the size safety limit".to_owned());
        }
        digest.update(&buffer[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn is_reparse(metadata: &Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn ordinary_directory(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if !path.is_absolute() || !metadata.is_dir() || is_reparse(&metadata) {
        return Err("FFmpeg installation requires an absolute ordinary application directory".to_owned());
    }
    Ok(())
}

fn destination_exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !is_reparse(&metadata)
            && metadata.len() <= MAX_EXE => Ok(true),
        Ok(_) => Err("Adjacent ffmpeg.exe is not an ordinary supported file; not replacing it".to_owned()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("Cannot inspect adjacent ffmpeg.exe: {error}")),
    }
}

struct Stage { path: PathBuf,

    keep: bool,
}

impl Stage {
    fn new(parent: &Path) -> Result<Self, String> {
        ordinary_directory(parent)?;
        for _ in 0..64 {
            let sequence = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".recorder-ffmpeg-download-{}-{sequence}",
                std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, keep: false }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("Cannot stage FFmpeg beside Recorder: {error}")),
            }
        }
        Err("Cannot reserve an unused FFmpeg staging directory".to_owned())
    }

    fn cleanup_installed(&mut self, replaced: bool) -> Result<(), String> {
        // Only called after installed validation succeeds. Never recursively delete
        // this directory: unexpected contents are not ours to remove.
        // Keep Drop from silently retrying or removing recovery after an error.
        self.keep = true;
        let cleanup = || -> io::Result<()> {
            fs::remove_file(self.path.join("archive.zip"))?;
            if replaced {
                fs::remove_file(self.path.join("previous-ffmpeg.exe"))?;
            }
            fs::remove_dir(&self.path)
        };
        cleanup().map_err(|error| format!(
            "FFmpeg installed and rechecked, but staging cleanup is incomplete: {error}. Remaining files retained in {}. Use Recheck to confirm the active executable.",
            self.path.display()))
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.keep {
            for name in ["archive.zip", "ffmpeg.exe"] {
                let _ = fs::remove_file(self.path.join(name));
            }
            let _ = fs::remove_dir(&self.path);
        }
    }
}

// Bound ZIP directory allocation before handing it to the archive parser.
// ZIP64/multidisk packages are unnecessary for the selected bounded asset.
fn zip_entry_count(input: &mut (impl Read + Seek)) -> Result<usize, String> {
    let length = input.seek(SeekFrom::End(0)).map_err(|error| error.to_string())?;
    if !(22..=MAX_ARCHIVE).contains(&length) {
        return Err("Invalid FFmpeg ZIP size".to_owned());
    }
    let tail_length = length.min(65557);
    input.seek(SeekFrom::End(-(tail_length as i64))).map_err(|error| error.to_string())?;
    let mut tail = vec![0u8; tail_length as usize];
    input.read_exact(&mut tail).map_err(|error| error.to_string())?;
    let end = (0..=tail.len() - 22).rev().find(|&offset| {
        tail[offset..offset + 4] == [0x50, 0x4b, 0x05, 0x06]
            && offset + 22 + u16::from_le_bytes([tail[offset + 20], tail[offset + 21]]) as usize
                == tail.len()
    }).ok_or_else(|| "FFmpeg ZIP has no valid end record".to_owned())?;
    let record = &tail[end..end + 22];
    let word = |offset| u16::from_le_bytes([record[offset], record[offset + 1]]);
    let dword = |offset| u32::from_le_bytes([
        record[offset], record[offset + 1], record[offset + 2], record[offset + 3],
    ]) as u64;
    let count = word(10) as usize;
    if word(4) != 0 || word(6) != 0 || word(8) as usize != count
        || count == 0 || count > MAX_ENTRIES || dword(12) > 4 * 1024 * 1024
        || dword(16) + dword(12) != length - tail_length + end as u64
    {
        return Err("Unsupported or oversized FFmpeg ZIP directory".to_owned());
    }
    input.seek(SeekFrom::Start(0)).map_err(|error| error.to_string())?;
    Ok(count)
}

fn safe_member(name: &str) -> bool {
    !name.is_empty()
        && !name.chars().any(|ch| ch.is_control() || ch == '\\' || ch == ':')
        && name.trim_end_matches('/').split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn executable_member(name: &str) -> bool {
    let parts: Vec<_> = name.split('/').collect();
    parts.len() == 3 && parts[0].starts_with("ffmpeg-")
        && parts[0].ends_with("-win64-gpl") && parts[1] == "bin" && parts[2] == "ffmpeg.exe"
}

fn extract_executable(archive_path: &Path, destination: &Path) -> Result<(), String> {
    let mut input = File::open(archive_path).map_err(|error| error.to_string())?;
    let count = zip_entry_count(&mut input)?;
    let mut archive = zip::ZipArchive::new(input)
        .map_err(|error| format!("Invalid FFmpeg ZIP: {error}"))?;
    if archive.len() != count {
        return Err("FFmpeg ZIP contains duplicate or inconsistent entries".to_owned());
    }
    let mut selected = None;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(|error| error.to_string())?;
        if !safe_member(entry.name()) || entry.is_symlink() || entry.encrypted() {
            return Err("FFmpeg ZIP contains an unsafe or encrypted entry".to_owned());
        }
        if executable_member(entry.name()) {
            if !entry.is_file() || entry.size() == 0 || entry.size() > MAX_EXE
                || selected.replace(index).is_some()
            {
                return Err("FFmpeg ZIP contains an invalid or ambiguous executable".to_owned());
            }
        }
    }
    let index = selected.ok_or_else(|| "FFmpeg ZIP lacks the expected win64 GPL bin/ffmpeg.exe".to_owned())?;
    let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
    let declared = entry.size();
    let mut output = OpenOptions::new().write(true).create_new(true).open(destination)
        .map_err(|error| error.to_string())?;
    if copy_bounded(&mut entry, &mut output, MAX_EXE, |_| {})? != declared {
        return Err("Incomplete extracted FFmpeg executable".to_owned());
    }
    output.sync_all().map_err(|error| error.to_string())?;
    drop(output);
    validate_pe(destination)
}

fn validate_pe(path: &Path) -> Result<(), String> {
    let mut input = File::open(path).map_err(|error| error.to_string())?;
    let length = input.metadata().map_err(|error| error.to_string())?.len();
    let mut dos = [0u8; 64];
    input.read_exact(&mut dos).map_err(|_| "Missing Windows executable header".to_owned())?;
    let offset = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as u64;
    if &dos[..2] != b"MZ" || offset < 64 || offset > length.saturating_sub(26) {
        return Err("Downloaded FFmpeg is not a supported Windows executable".to_owned());
    }
    input.seek(SeekFrom::Start(offset)).map_err(|error| error.to_string())?;
    let mut pe = [0u8; 26];
    input.read_exact(&mut pe).map_err(|error| error.to_string())?;
    if &pe[..4] != b"PE\0\0" || pe[4..6] != [0x64, 0x86] || pe[24..26] != [0x0b, 0x02] {
        return Err("Downloaded FFmpeg is not a Windows x86_64 executable".to_owned());
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn retry_sharing_conflicts(
    mut retries: u32,
    mut attempt: impl FnMut() -> io::Result<()>,
    mut wait: impl FnMut(),
) -> io::Result<()> {
    loop {
        match attempt() {
            Err(error) if error.raw_os_error() == Some(32) && retries > 0 => {
                retries -= 1;
                wait();
            }
            result => return result,
        }
    }
}

#[cfg(windows)]
fn commit_file(source: &Path, destination: &Path, backup: &Path, replace: bool) -> Result<(), String> {
    // At most twenty 100 ms pauses; native filesystem calls have their own duration.
    commit_file_with_retry(source, destination, backup, replace, 20,
        || std::thread::sleep(Duration::from_millis(100))).map_err(|error| error.to_string())
}

#[cfg(windows)]
fn commit_file_with_retry(
    source: &Path, destination: &Path, backup: &Path, replace: bool,
    retries: u32, wait: impl FnMut(),
) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, ReplaceFileW};
    let wide = |path: &Path| path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let source = wide(source);
    let destination = wide(destination);
    let backup = wide(backup);
    retry_sharing_conflicts(retries, || {
        // Retry only sharing violations, never partial-rename or unclassified failures.
        // First installation never replaces a racing destination.
        let result = unsafe {
            if replace {
                ReplaceFileW(destination.as_ptr(), source.as_ptr(), backup.as_ptr(),
                    0, std::ptr::null(), std::ptr::null())
            } else {
                MoveFileExW(source.as_ptr(), destination.as_ptr(), 0)
            }
        };
        if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }, wait)
}

#[cfg(not(windows))]
fn commit_file(source: &Path, destination: &Path, backup: &Path, replace: bool) -> Result<(), String> {
    // Offline fixtures can exercise installer transactions on non-Windows hosts.
    if replace {
        let mut saved = OpenOptions::new().write(true).create_new(true).open(backup)
            .map_err(|error| error.to_string())?;
        copy_bounded(File::open(destination).map_err(|error| error.to_string())?,
            &mut saved, MAX_EXE, |_| {})?;
        saved.sync_all().map_err(|error| error.to_string())?;
        drop(saved);
        fs::rename(source, destination).map_err(|error| error.to_string())
    } else {
        fs::hard_link(source, destination).map_err(|error| error.to_string())?;
        fs::remove_file(source).map_err(|error| error.to_string())
    }
}

fn install_with(
    directory: &Path, checksum: &str,
    fetch: impl FnOnce(&Path) -> Result<(), String>,
    mut validate: impl FnMut(&Path) -> Result<VerifiedFfmpeg, String>,
    progress: &impl Fn(&str),
) -> Result<VerifiedFfmpeg, String> {
    ordinary_directory(directory)?;
    let destination = directory.join("ffmpeg.exe");
    destination_exists(&destination)?;
    let mut stage = Stage::new(directory)?;
    let archive = stage.path.join("archive.zip");
    let candidate = stage.path.join("ffmpeg.exe");
    let backup = stage.path.join("previous-ffmpeg.exe");
    fetch(&archive)?;
    progress("Verifying FFmpeg release SHA-256...");
    if digest_file(&archive)? != checksum.to_ascii_lowercase() {
        return Err("FFmpeg checksum mismatch: release changed or download was damaged. Try Download again; current executable was not changed.".to_owned());
    }
    progress("Extracting Windows x86_64 ffmpeg.exe...");
    extract_executable(&archive, &candidate)?;
    progress("Validating downloaded FFmpeg before replacement...");
    validate(&candidate)?;
    let replace = destination_exists(&destination)?;
    progress("Installing FFmpeg beside Recorder...");
    // Keep recovery material if commit or rollback has an uncertain outcome.
    stage.keep = true;
    commit_file(&candidate, &destination, &backup, replace).map_err(|error| {
        format!("Cannot install FFmpeg: {error}. Close programs using FFmpeg and retry. Recovery files retained in {}",
            stage.path.display())
    })?;
    progress("Rechecking installed FFmpeg...");
    let found = match validate(&destination) {
        Ok(found) => found,
        Err(error) => {
            let rollback = if replace {
                commit_file(&backup, &destination, &stage.path.join("failed-ffmpeg.exe"), true)
            } else {
                fs::rename(&destination, &candidate).map_err(|error| error.to_string())
            };
            let recovery = match rollback {
                Ok(()) if replace => "Previous FFmpeg restored.".to_owned(),
                Ok(()) => "Failed first installation moved back into staging.".to_owned(),
                Err(reason) => format!("Automatic recovery failed: {reason}. Preserve recovery files."),
            };
            return Err(format!("Installed FFmpeg failed recheck: {error}. {recovery} Recovery folder: {}",
                stage.path.display()));
        }
    };
    stage.cleanup_installed(replace)?;
    progress("FFmpeg installed and rechecked beside Recorder. Temporary download files removed.");
    Ok(found)
}

pub(crate) fn install_latest(progress: impl Fn(&str)) -> Result<VerifiedFfmpeg, String> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("Download supports only Windows x86_64".to_owned());
    }
    let application = std::env::current_exe().and_then(|path| path.canonicalize())
        .map_err(|error| format!("Cannot locate Recorder: {error}"))?;
    if application.file_name().is_some_and(|name| name.eq_ignore_ascii_case("ffmpeg.exe")) {
        return Err("Cannot install when Recorder itself is named ffmpeg.exe".to_owned());
    }
    let directory = application.parent().ok_or_else(|| "Recorder has no application directory".to_owned())?;
    progress("Connecting to FFmpeg-Builds latest release...");
    let client = client()?;
    let checksum = fetch_checksum(&client)?;
    install_with(directory, &checksum, |path| fetch_archive(&client, path, &progress),
        validate_executable, &progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use zip::write::SimpleFileOptions;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let mut stage = Stage::new(&std::env::temp_dir()).unwrap();
            stage.keep = true;
            Self(stage.path.clone())
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn pe() -> Vec<u8> {
        let mut bytes = vec![0u8; 128];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
        bytes[64..68].copy_from_slice(b"PE\0\0");
        bytes[68..70].copy_from_slice(&[0x64, 0x86]);
        bytes[88..90].copy_from_slice(&[0x0b, 0x02]);
        bytes
    }
    fn package(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            writer.start_file(*name, SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }
    fn good_package() -> Vec<u8> {
        package(&[
            ("ffmpeg-master-latest-win64-gpl/bin/ffmpeg.exe", &pe()),
            ("ffmpeg-master-latest-win64-gpl/bin/ffprobe.exe", b"not installed"),
        ])
    }
    fn hash(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
    fn fake_validate(path: &Path) -> Result<VerifiedFfmpeg, String> {
        validate_pe(path)?;
        Ok(VerifiedFfmpeg { path: path.canonicalize().unwrap(), version: "ffmpeg version fixture".to_owned(), video_sync: crate::ffmpeg_compat::VideoSyncMode::FpsMode })
    }
    fn install(directory: &Path, bytes: &[u8], checksum: &str) -> Result<VerifiedFfmpeg, String> {
        install_with(directory, checksum,
            |path| fs::write(path, bytes).map_err(|error| error.to_string()),
            fake_validate, &|_| {})
    }

    #[test]
    fn exact_asset_checksum_is_required_once() {
        let digest = "a".repeat(64);
        assert_eq!(parse_checksum(&format!("{digest}  {ASSET}\n")).unwrap(), digest);
        assert_eq!(parse_checksum(&format!("{digest} *{ASSET}\n")).unwrap(), digest);
        assert!(parse_checksum(&format!("{digest} {ASSET}-shared\n")).is_err());
        assert!(parse_checksum(&format!("bad {ASSET}\n")).is_err());
        assert!(parse_checksum(&format!("{digest} {ASSET}\n{digest} {ASSET}\n")).is_err());
    }

    #[test]
    fn redirects_require_allowed_https_hosts_and_paths() {
        assert!(allowed_url(&Url::parse(&format!("{RELEASE}/{ASSET}")).unwrap()));
        assert!(allowed_url(&Url::parse("https://release-assets.githubusercontent.com/asset?sig=fixture").unwrap()));
        for url in [
            "http://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/checksums.sha256",
            "https://github.com/other/repository/releases/download/latest/checksums.sha256",
            "https://release-assets.githubusercontent.com.evil.example/asset",
            "https://user:secret@release-assets.githubusercontent.com/asset",
            "https://release-assets.githubusercontent.com:8443/asset",
        ] {
            assert!(!allowed_url(&Url::parse(url).unwrap()), "{url}");
        }
    }

    #[test]
    fn transfer_limits_and_interruption_fail_closed() {
        let mut output = Vec::new();
        assert_eq!(copy_bounded(Cursor::new(b"abc"), &mut output, 3, |_| {}).unwrap(), 3);
        assert_eq!(output, b"abc");
        assert!(copy_bounded(Cursor::new(b"abcd"), Vec::new(), 3, |_| {}).is_err());
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::new(io::ErrorKind::ConnectionReset, "fixture interruption"))
            }
        }
        assert!(copy_bounded(Broken, Vec::new(), 3, |_| {}).is_err());
    }

    #[test]
    fn first_install_flattens_only_ffmpeg_and_preserves_unrelated_files() {
        let fixture = Fixture::new();
        fs::write(fixture.0.join("keep.txt"), b"keep").unwrap();
        let bytes = good_package();
        let found = install(&fixture.0, &bytes, &hash(&bytes)).unwrap();
        assert_eq!(found.path, fixture.0.join("ffmpeg.exe").canonicalize().unwrap());
        assert_eq!(fs::read(found.path).unwrap(), pe());
        assert_eq!(fs::read(fixture.0.join("keep.txt")).unwrap(), b"keep");
        assert!(!fixture.0.join("ffprobe.exe").exists());
        assert!(!fixture.0.join("bin").exists());
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 2);
    }

    #[test]
    fn replacement_cleans_its_stage_but_preserves_unrelated_files_and_older_folders() {
        let fixture = Fixture::new();
        fs::write(fixture.0.join("ffmpeg.exe"), b"old").unwrap();
        fs::write(fixture.0.join("keep.txt"), b"keep").unwrap();
        let older = fixture.0.join(".converter-ffmpeg-download-older");
        fs::create_dir(&older).unwrap();
        fs::write(older.join("previous-ffmpeg.exe"), b"older recovery").unwrap();
        let bytes = good_package();
        let found = install(&fixture.0, &bytes, &hash(&bytes)).unwrap();
        assert_eq!(found.path, fixture.0.join("ffmpeg.exe").canonicalize().unwrap());
        assert_eq!(fs::read(found.path).unwrap(), pe());
        assert_eq!(fs::read(fixture.0.join("keep.txt")).unwrap(), b"keep");
        assert_eq!(fs::read(older.join("previous-ffmpeg.exe")).unwrap(), b"older recovery");
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 3);
    }

    #[test]
    fn unexpected_staging_contents_are_preserved_and_cleanup_failure_is_reported() {
        let fixture = Fixture::new();
        let destination = fixture.0.join("ffmpeg.exe");
        fs::write(&destination, b"old").unwrap();
        let bytes = good_package();
        let mut stage_path = None;
        let error = install_with(&fixture.0, &hash(&bytes),
            |path| fs::write(path, &bytes).map_err(|error| error.to_string()),
            |path| {
                let found = fake_validate(path)?;
                if path == destination {
                    let stage = stage_path.as_ref().unwrap();
                    fs::write(Path::new(stage).join("unrelated.txt"), b"keep")
                        .map_err(|error| error.to_string())?;
                } else {
                    stage_path = Some(path.parent().unwrap().to_path_buf());
                }
                Ok(found)
            }, &|_| {}).unwrap_err();
        assert!(error.contains("installed and rechecked"));
        assert!(error.contains("cleanup is incomplete"));
        assert!(error.contains("Recheck"));
        let stage = stage_path.unwrap();
        assert!(error.contains(&stage.display().to_string()));
        assert_eq!(fs::read(&destination).unwrap(), pe());
        assert_eq!(fs::read(stage.join("unrelated.txt")).unwrap(), b"keep");
        assert!(!stage.join("archive.zip").exists());
        assert!(!stage.join("previous-ffmpeg.exe").exists());
    }

    #[test]
    fn failed_archive_cleanup_preserves_the_backup_and_reports_the_remaining_stage() {
        let fixture = Fixture::new();
        let destination = fixture.0.join("ffmpeg.exe");
        fs::write(&destination, b"old").unwrap();
        let bytes = good_package();
        let mut stage_path = None;
        let error = install_with(&fixture.0, &hash(&bytes),
            |path| fs::write(path, &bytes).map_err(|error| error.to_string()),
            |path| {
                let found = fake_validate(path)?;
                if path == destination {
                    let archive = Path::new(stage_path.as_ref().unwrap()).join("archive.zip");
                    // Induce a deterministic cleanup failure without permission changes.
                    fs::remove_file(&archive).map_err(|error| error.to_string())?;
                    fs::create_dir(&archive).map_err(|error| error.to_string())?;
                    fs::write(archive.join("unrelated.txt"), b"keep")
                        .map_err(|error| error.to_string())?;
                } else {
                    stage_path = Some(path.parent().unwrap().to_path_buf());
                }
                Ok(found)
            }, &|_| {}).unwrap_err();
        assert!(error.contains("installed and rechecked"));
        assert!(error.contains("cleanup is incomplete"));
        let stage = stage_path.unwrap();
        assert_eq!(fs::read(&destination).unwrap(), pe());
        assert_eq!(fs::read(stage.join("previous-ffmpeg.exe")).unwrap(), b"old");
        assert_eq!(fs::read(stage.join("archive.zip/unrelated.txt")).unwrap(), b"keep");
    }

    #[test]
    fn checksum_bad_zip_and_bad_executable_preserve_the_original() {
        let fixture = Fixture::new();
        let destination = fixture.0.join("ffmpeg.exe");
        fs::write(&destination, b"old").unwrap();
        let good = good_package();
        assert!(install(&fixture.0, &good, &"0".repeat(64)).is_err());
        for bytes in [
            b"not a ZIP".to_vec(),
            package(&[("ffmpeg-master-latest-win64-gpl/bin/ffmpeg.exe", b"not PE")]),
            package(&[("other.exe", &pe())]),
        ] {
            assert!(install(&fixture.0, &bytes, &hash(&bytes)).is_err());
            assert_eq!(fs::read(&destination).unwrap(), b"old");
        }
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1);
    }

    #[test]
    fn unsafe_and_ambiguous_zip_members_are_rejected() {
        let fixture = Fixture::new();
        for name in ["../outside.exe", "/outside.exe", "C:/outside.exe", "a\\outside.exe"] {
            assert!(!safe_member(name));
        }
        let bytes = package(&[
            ("ffmpeg-master-latest-win64-gpl/bin/ffmpeg.exe", &pe()),
            ("../outside.exe", b"bad"),
        ]);
        assert!(install(&fixture.0, &bytes, &hash(&bytes)).is_err());
        let bytes = package(&[
            ("ffmpeg-a-win64-gpl/bin/ffmpeg.exe", &pe()),
            ("ffmpeg-b-win64-gpl/bin/ffmpeg.exe", &pe()),
        ]);
        assert!(install(&fixture.0, &bytes, &hash(&bytes)).is_err());
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 0);
    }

    #[test]
    fn oversized_zip_directory_is_rejected_before_parsing() {
        let mut bytes = good_package();
        let end = bytes.len() - 22;
        bytes[end + 8..end + 10].copy_from_slice(&5000u16.to_le_bytes());
        bytes[end + 10..end + 12].copy_from_slice(&5000u16.to_le_bytes());
        assert!(zip_entry_count(&mut Cursor::new(bytes)).is_err());
    }

    #[test]
    fn interrupted_download_and_failed_prevalidation_preserve_the_original() {
        let fixture = Fixture::new();
        let destination = fixture.0.join("ffmpeg.exe");
        fs::write(&destination, b"old").unwrap();
        let result = install_with(&fixture.0, &"0".repeat(64), |path| {
            fs::write(path, b"partial").unwrap();
            Err("fixture interrupted".to_owned())
        }, fake_validate, &|_| {});
        assert!(result.is_err());
        let bytes = good_package();
        let result = install_with(&fixture.0, &hash(&bytes),
            |path| fs::write(path, &bytes).map_err(|error| error.to_string()),
            |_| Err("fixture validation rejected".to_owned()), &|_| {});
        assert!(result.is_err());
        assert_eq!(fs::read(destination).unwrap(), b"old");
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1);
    }

    #[test]
    fn failed_installed_recheck_restores_the_previous_executable() {
        let fixture = Fixture::new();
        let destination = fixture.0.join("ffmpeg.exe");
        fs::write(&destination, b"old").unwrap();
        let bytes = good_package();
        let result = install_with(&fixture.0, &hash(&bytes),
            |path| fs::write(path, &bytes).map_err(|error| error.to_string()),
            |path| if path == destination {
                Err("fixture final recheck failure".to_owned())
            } else {
                fake_validate(path)
            }, &|_| {});
        assert!(result.unwrap_err().contains("Previous FFmpeg restored"));
        assert_eq!(fs::read(destination).unwrap(), b"old");
        let recovery = fs::read_dir(&fixture.0).unwrap().map(|entry| entry.unwrap().path())
            .find(|path| path.is_dir()).unwrap();
        assert!(recovery.join("archive.zip").is_file());
        assert_eq!(fs::read(recovery.join("failed-ffmpeg.exe")).unwrap(), pe());
    }

    #[test]
    fn a_directory_named_ffmpeg_is_never_replaced() {
        let fixture = Fixture::new();
        fs::create_dir(fixture.0.join("ffmpeg.exe")).unwrap();
        let bytes = good_package();
        assert!(install(&fixture.0, &bytes, &hash(&bytes)).is_err());
        assert!(fixture.0.join("ffmpeg.exe").is_dir());
    }

    #[test]
    fn sharing_conflicts_stop_at_the_retry_budget_with_the_raw_error() {
        let mut attempts = 0;
        let mut waits = 0;
        let error = retry_sharing_conflicts(3, || {
            attempts += 1;
            Err(io::Error::from_raw_os_error(32))
        }, || waits += 1).unwrap_err();
        assert_eq!(attempts, 4);
        assert_eq!(waits, 3);
        assert_eq!(error.raw_os_error(), Some(32));
    }

    #[test]
    fn sharing_conflicts_stop_immediately_after_success() {
        let mut attempts = 0;
        let mut waits = 0;
        retry_sharing_conflicts(3, || {
            attempts += 1;
            if attempts == 1 { Err(io::Error::from_raw_os_error(32)) } else { Ok(()) }
        }, || waits += 1).unwrap();
        assert_eq!(attempts, 2);
        assert_eq!(waits, 1);
    }

    #[test]
    fn unrelated_and_partial_replacement_errors_are_not_retried() {
        for code in [5, 33, 80, 1175, 1176, 1177] {
            let mut attempts = 0;
            let mut waits = 0;
            let error = retry_sharing_conflicts(3, || {
                attempts += 1;
                Err(io::Error::from_raw_os_error(code))
            }, || waits += 1).unwrap_err();
            assert_eq!(error.raw_os_error(), Some(code));
            assert_eq!(attempts, 1);
            assert_eq!(waits, 0);
        }
        let mut waits = 0;
        let error = retry_sharing_conflicts(3,
            || Err(io::Error::other("unclassified failure")), || waits += 1).unwrap_err();
        assert_eq!(error.to_string(), "unclassified failure");
        assert_eq!(waits, 0);
    }

    #[cfg(windows)]
    #[test]
    fn a_released_destination_lock_allows_the_next_replacement_attempt() {
        use std::os::windows::fs::OpenOptionsExt;
        let fixture = Fixture::new();
        let destination = fixture.0.join("ffmpeg.exe");
        let candidate = fixture.0.join("candidate.exe");
        let backup = fixture.0.join("previous-ffmpeg.exe");
        fs::write(&destination, b"old").unwrap();
        fs::write(&candidate, pe()).unwrap();
        let mut lock = Some(OpenOptions::new().read(true).share_mode(0)
            .open(&destination).unwrap());
        let mut waits = 0;
        commit_file_with_retry(&candidate, &destination, &backup, true, 3, || {
            waits += 1;
            drop(lock.take());
        }).unwrap();
        assert!(waits > 0 && waits <= 3);
        assert_eq!(fs::read(&destination).unwrap(), pe());
        assert_eq!(fs::read(&backup).unwrap(), b"old");
        assert!(!candidate.exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_destination_does_not_delete_the_previous_executable() {
        use std::os::windows::fs::OpenOptionsExt;
        let fixture = Fixture::new();
        let destination = fixture.0.join("ffmpeg.exe");
        let candidate = fixture.0.join("candidate.exe");
        let backup = fixture.0.join("previous-ffmpeg.exe");
        let unrelated = fixture.0.join("unrelated.txt");
        fs::write(&destination, b"old").unwrap();
        fs::write(&candidate, pe()).unwrap();
        fs::write(&unrelated, b"keep").unwrap();
        let lock = OpenOptions::new().read(true).share_mode(0).open(&destination).unwrap();
        let mut waits = 0;
        // Exercise the real Windows commit without the production sleep budget.
        let error = commit_file_with_retry(&candidate, &destination, &backup, true,
            2, || waits += 1).unwrap_err();
        drop(lock);
        assert_eq!(error.raw_os_error(), Some(32));
        assert_eq!(waits, 2);
        assert_eq!(fs::read(&destination).unwrap(), b"old");
        assert_eq!(fs::read(&candidate).unwrap(), pe());
        assert_eq!(fs::read(&unrelated).unwrap(), b"keep");
        assert!(!backup.exists());
    }
}