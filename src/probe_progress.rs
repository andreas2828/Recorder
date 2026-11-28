use super::{CapturedOutput, RunError};
use crate::media::{duration_from_diagnostic, ProgressSnapshot};
use std::io::Read;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

const MAX_PROGRESS_LINE: usize = 4096;

#[derive(Clone, Debug, Default)]
pub(crate) struct ProbeProgress {
    pub progress: ProgressSnapshot,
    pub duration: Option<Duration>,
}

#[derive(Default)]
struct State {
    revision: u64,
    latest: ProbeProgress,
}

#[derive(Clone, Default)]
pub(super) struct Tracker {
    state: Arc<Mutex<State>>,
    published: u64,
}

impl Tracker {
    fn line(&self, bytes: &[u8], diagnostic: bool) {
        let text = String::from_utf8_lossy(bytes);
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if diagnostic {
            if let Some(duration) = duration_from_diagnostic(&text) {
                if state.latest.duration != Some(duration) {
                    state.latest.duration = Some(duration);
                    state.revision = state.revision.wrapping_add(1);
                }
            }
        } else if text.split_once('=').is_some_and(|(key, _)| {
            matches!(key, "frame" | "out_time" | "out_time_us" | "out_time_ms" | "speed" | "progress")
        }) {
            state.latest.progress.apply_line(&text);
            state.revision = state.revision.wrapping_add(1);
        }
    }

    pub(super) fn publish(&mut self, notify: &mut dyn FnMut(ProbeProgress)) {
        let update = {
            let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            if state.revision == self.published { return; }
            self.published = state.revision;
            state.latest.clone()
        };
        // Never call queue/UI code while holding the pipe-reader state lock.
        notify(update);
    }
}

fn read_tapped(
    mut reader: impl Read, limit: usize, tracker: &Tracker, diagnostic: bool,
) -> Result<CapturedOutput, String> {
    let mut retained = Vec::with_capacity(limit.min(4096));
    let mut buffer = [0_u8; 4096];
    let mut line = Vec::with_capacity(MAX_PROGRESS_LINE);
    let mut oversized = false;
    let mut truncated = false;
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.to_string()),
        };
        let keep = count.min(limit.saturating_sub(retained.len()));
        retained.extend_from_slice(&buffer[..keep]);
        truncated |= keep < count;
        for byte in &buffer[..count] {
            if *byte == b'\n' {
                if !oversized { tracker.line(&line, diagnostic); }
                line.clear();
                oversized = false;
            } else if line.len() < MAX_PROGRESS_LINE {
                line.push(*byte);
            } else {
                oversized = true;
            }
        }
    }
    if !line.is_empty() && !oversized { tracker.line(&line, diagnostic); }
    Ok(CapturedOutput {
        text: String::from_utf8_lossy(&retained).into_owned(),
        truncated,
    })
}

pub(super) fn start_capture(
    reader: impl Read + Send + 'static,
    limit: usize,
    name: &str,
    tracker: Tracker,
    diagnostic: bool,
) -> Result<mpsc::Receiver<Result<CapturedOutput, String>>, RunError> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new().name(name.to_owned()).spawn(move || {
        let _ = sender.send(read_tapped(reader, limit, &tracker, diagnostic));
    }).map_err(|error| RunError::Capture(error.to_string()))?;
    Ok(receiver)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct Chunked(Cursor<Vec<u8>>);

    impl Read for Chunked {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let count = buffer.len().min(3);
            self.0.read(&mut buffer[..count])
        }
    }

    #[test]
    fn progress_updates_continue_after_capture_retention_and_oversized_lines() {
        let mut tracker = Tracker::default();
        let mut stdout = vec![b'x'; MAX_PROGRESS_LINE * 3];
        stdout.extend_from_slice(
            b"\nframe=100\nout_time_us=2000000\nspeed=2.0x\nprogress=end\n"
        );
        let captured = read_tapped(Cursor::new(stdout), 32, &tracker, false).unwrap();
        assert_eq!(captured.text.len(), 32);
        assert!(captured.truncated);
        let mut stderr = vec![b'y'; MAX_PROGRESS_LINE * 3];
        stderr.extend_from_slice(b"\nDuration: 00:00:04.00, start: 0\n");
        let diagnostic = read_tapped(Cursor::new(stderr), 16, &tracker, true).unwrap();
        assert!(diagnostic.truncated);
        let mut updates = Vec::new();
        tracker.publish(&mut |update| updates.push(update));
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].duration, Some(Duration::from_secs(4)));
        assert_eq!(updates[0].progress.frame, Some(100));
        assert_eq!(updates[0].progress.output_time, Some(Duration::from_secs(2)));
        assert_eq!(updates[0].progress.speed, Some(2.0));
        assert!(updates[0].progress.stream_finished);
        tracker.publish(&mut |_| panic!("Unchanged state must not be published twice"));
    }

    #[test]
    fn partial_reads_and_final_unterminated_progress_lines_are_handled() {
        let mut tracker = Tracker::default();
        let input = b"frame=25\nout_time_us=500000\nspeed=0.5x\nprogress=continue".to_vec();
        read_tapped(Chunked(Cursor::new(input)), 4096, &tracker, false).unwrap();
        tracker.publish(&mut |update| {
            assert_eq!(update.progress.frame, Some(25));
            assert_eq!(update.progress.output_time, Some(Duration::from_millis(500)));
            assert_eq!(update.progress.speed, Some(0.5));
            assert!(!update.progress.stream_finished);
        });
        assert!(tracker.published > 0);
    }
}