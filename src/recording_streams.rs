use std::collections::VecDeque;
use std::io::Read;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Instant;

use crate::media::ProgressSnapshot;

const MAX_LINE_BYTES: usize = 4096;
const MAX_LOG_BYTES: usize = 16 * 1024;
const MAX_LOG_LINES: usize = 64;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
pub(crate) struct Capture {
    progress: ProgressSnapshot,
    lines: VecDeque<String>,
    bytes: usize,
}

impl Capture {
    pub(crate) fn snapshot(&self) -> (ProgressSnapshot, String) {
        let mut diagnostics = String::with_capacity(self.bytes);
        for line in &self.lines {
            diagnostics.push_str(line);
        }
        (self.progress.clone(), diagnostics)
    }

    fn line(&mut self, bytes: &[u8], truncated: bool, diagnostic: bool) {
        let text = String::from_utf8_lossy(bytes);
        if !diagnostic {
            if !truncated {
                self.progress.apply_line(&text);
            }
            return;
        }
        let mut text = text.into_owned();
        if truncated {
            text.push_str(" [line truncated]");
        }
        text.push('\n');
        self.bytes += text.len();
        self.lines.push_back(text);
        while self.bytes > MAX_LOG_BYTES || self.lines.len() > MAX_LOG_LINES {
            if let Some(line) = self.lines.pop_front() {
                self.bytes -= line.len();
            }
        }
    }
}

fn drain_lines(mut reader: impl Read, capture: &Mutex<Capture>, diagnostic: bool) -> Result<(), String> {
    let mut buffer = [0_u8; 4096];
    let mut line = Vec::with_capacity(MAX_LINE_BYTES);
    let mut truncated = false;
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("Cannot read encoder output: {error}")),
        };
        for byte in &buffer[..count] {
            if *byte == b'\n' {
                lock(capture).line(&line, truncated, diagnostic);
                line.clear();
                truncated = false;
            } else if line.len() < MAX_LINE_BYTES {
                line.push(*byte);
            } else {
                truncated = true;
            }
        }
    }
    if !line.is_empty() || truncated {
        lock(capture).line(&line, truncated, diagnostic);
    }
    Ok(())
}

pub(crate) fn start_reader(
    reader: impl Read + Send + 'static,
    capture: Arc<Mutex<Capture>>,
    diagnostic: bool,
) -> Result<Receiver<Result<(), String>>, String> {
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name(if diagnostic { "recording-diagnostics" } else { "recording-progress" }.to_owned())
        .spawn(move || {
            let _ = sender.send(drain_lines(reader, &capture, diagnostic));
        })
        .map_err(|error| format!("Cannot start encoder pipe reader: {error}"))?;
    Ok(receiver)
}

pub(crate) fn finish_reader(receiver: Receiver<Result<(), String>>, deadline: Instant) -> Result<(), String> {
    receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|error| format!("Encoder pipe did not close cleanly: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Duration;

    #[test]
    fn diagnostic_flood_and_newline_free_output_remain_bounded_and_are_drained() {
        let capture = Mutex::new(Capture::default());
        let mut source = Cursor::new("retained diagnostic\n".repeat(10000).into_bytes());
        let length = source.get_ref().len() as u64;
        drain_lines(&mut source, &capture, true).unwrap();
        assert_eq!(source.position(), length);
        let (_, diagnostics) = lock(&capture).snapshot();
        assert!(diagnostics.len() <= MAX_LOG_BYTES);
        assert!(diagnostics.lines().count() <= MAX_LOG_LINES);
        let mut source = Cursor::new(vec![b'x'; 1024 * 1024]);
        drain_lines(&mut source, &capture, true).unwrap();
        assert_eq!(source.position(), 1024 * 1024);
        let (_, diagnostics) = lock(&capture).snapshot();
        assert!(diagnostics.len() <= MAX_LOG_BYTES);
        assert!(diagnostics.contains("[line truncated]"));
    }

    #[test]
    fn oversized_progress_is_ignored_and_later_unterminated_progress_is_preserved() {
        let capture = Mutex::new(Capture::default());
        let mut bytes = vec![b'x'; MAX_LINE_BYTES + 100];
        bytes.extend_from_slice(b"\nframe=12\nout_time_us=2000000\nprogress=end");
        drain_lines(Cursor::new(bytes), &capture, false).unwrap();
        let (progress, diagnostics) = lock(&capture).snapshot();
        assert_eq!(progress.frame, Some(12));
        assert_eq!(progress.output_time, Some(Duration::from_secs(2)));
        assert!(progress.stream_finished);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn independent_readers_finish_and_propagate_read_failures() {
        let capture = Arc::new(Mutex::new(Capture::default()));
        let reader = start_reader(Cursor::new(b"frame=2\nprogress=end"), capture.clone(), false).unwrap();
        finish_reader(reader, Instant::now() + Duration::from_secs(5)).unwrap();
        assert_eq!(lock(&capture).snapshot().0.frame, Some(2));
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("controlled read failure"))
            }
        }
        let reader = start_reader(Broken, capture, true).unwrap();
        assert!(finish_reader(reader, Instant::now() + Duration::from_secs(5))
            .unwrap_err().contains("controlled read failure"));
    }
}