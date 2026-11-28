use std::fmt;
use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
#[cfg(not(windows))]
use std::process::Child;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

#[path = "probe_progress.rs"]
mod progress;
pub(crate) use progress::ProbeProgress;

pub const MAX_STDOUT_BYTES: usize = 64 * 1024;
pub const MAX_STDERR_BYTES: usize = 32 * 1024;

#[derive(Debug)]
pub struct CapturedOutput {
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug)]
pub struct ProcessOutput {
    pub status: ExitStatus,
    pub stdout: CapturedOutput,
    pub stderr: CapturedOutput,
}

#[derive(Debug)]
pub enum RunError {
    Spawn(String),
    Wait(String),
    TimedOut,
    Cancelled,
    Capture(String),
}

impl fmt::Display for RunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn(message) => write!(formatter, "Could not start executable: {message}"),
            Self::Wait(message) => write!(formatter, "Could not monitor executable: {message}"),
            Self::TimedOut => write!(formatter, "Executable validation timed out"),
            Self::Cancelled => write!(formatter, "Executable probe cancelled"),
            Self::Capture(message) => write!(formatter, "Could not capture diagnostics: {message}"),
        }
    }
}

impl std::error::Error for RunError {}

#[cfg(windows)]
type ManagedChild = crate::platform::ContainedChild;
#[cfg(not(windows))]
type ManagedChild = Child;

struct ChildGuard(ManagedChild);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn read_bounded(mut reader: impl Read, limit: usize) -> Result<CapturedOutput, String> {
    let mut retained = Vec::with_capacity(limit.min(4096));
    let mut buffer = [0_u8; 4096];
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
        // Continue draining after the retention limit to avoid a full-pipe deadlock.
    }

    Ok(CapturedOutput {
        text: String::from_utf8_lossy(&retained).into_owned(),
        truncated,
    })
}

fn start_capture(
    reader: impl Read + Send + 'static,
    limit: usize,
    name: &str,
) -> Result<Receiver<Result<CapturedOutput, String>>, RunError> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let _ = sender.send(read_bounded(reader, limit));
        })
        .map_err(|error| RunError::Capture(error.to_string()))?;
    Ok(receiver)
}

fn finish_capture(
    receiver: Receiver<Result<CapturedOutput, String>>,
    deadline: Instant,
) -> Result<CapturedOutput, RunError> {
    match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(error)) => Err(RunError::Capture(error)),
        Err(RecvTimeoutError::Timeout) => Err(RunError::TimedOut),
        Err(RecvTimeoutError::Disconnected) => {
            Err(RunError::Capture("Diagnostic reader disconnected".to_owned()))
        }
    }
}

/// Executes an explicit program and argument array without introducing a shell.
/// This runner is for short probes, not long-lived recording jobs.
pub fn run_bounded(command: Command, timeout: Duration) -> Result<ProcessOutput, RunError> {
    run_bounded_cancellable(command, timeout, || false)
}

/// Cancellation is checked before process creation and at each polling checkpoint.
/// Native process creation and filesystem calls remain cooperatively bounded.
pub fn run_bounded_cancellable(
    command: Command,
    timeout: Duration,
    cancelled: impl Fn() -> bool,
) -> Result<ProcessOutput, RunError> {
    run_monitored(command, timeout, cancelled, None)
}

#[cfg(test)]
pub(crate) fn run_bounded_cancellable_observed(
    command: Command,
    timeout: Duration,
    cancelled: impl Fn() -> bool,
    mut observer: impl FnMut(ProbeProgress),
) -> Result<ProcessOutput, RunError> {
    run_monitored(command, timeout, cancelled, Some(&mut observer))
}

fn run_monitored(
    mut command: Command,
    timeout: Duration,
    cancelled: impl Fn() -> bool,
    mut observer: Option<&mut dyn FnMut(ProbeProgress)>,
) -> Result<ProcessOutput, RunError> {
    if cancelled() {
        return Err(RunError::Cancelled);
    }
    if timeout.is_zero() {
        return Err(RunError::TimedOut);
    }

    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }

    let deadline = Instant::now() + timeout;
    #[cfg(windows)]
    let raw_child = crate::platform::ContainedChild::spawn(command)
        .map_err(|error| RunError::Spawn(error.to_string()))?;
    #[cfg(not(windows))]
    let raw_child = command.spawn()
        .map_err(|error| RunError::Spawn(error.to_string()))?;
    let mut child = ChildGuard(raw_child);

    let stdout_pipe = child
        .0
        .stdout
        .take()
        .ok_or_else(|| RunError::Capture("Missing stdout pipe".to_owned()))?;
    let stderr_pipe = child
        .0
        .stderr
        .take()
        .ok_or_else(|| RunError::Capture("Missing stderr pipe".to_owned()))?;

    let mut observations = observer.is_some().then(progress::Tracker::default);
    let stdout_reader = match &observations {
        Some(tracker) => progress::start_capture(
            stdout_pipe, MAX_STDOUT_BYTES, "probe-stdout", tracker.clone(), false,
        )?,
        None => start_capture(stdout_pipe, MAX_STDOUT_BYTES, "probe-stdout")?,
    };
    let stderr_reader = match &observations {
        Some(tracker) => progress::start_capture(
            stderr_pipe, MAX_STDERR_BYTES, "probe-stderr", tracker.clone(), true,
        )?,
        None => start_capture(stderr_pipe, MAX_STDERR_BYTES, "probe-stderr")?,
    };

    let status = loop {
        if let Some(tracker) = observations.as_mut() {
            if let Some(notify) = observer.as_mut() {
                tracker.publish(&mut **notify);
            }
        }
        if cancelled() {
            break Err(RunError::Cancelled);
        }
        match child.0.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(error) => break Err(RunError::Wait(error.to_string())),
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break Err(RunError::TimedOut);
        }
        thread::sleep(remaining.min(Duration::from_millis(10)));
    };

    // Close the owned process tree before collecting both pipe-reader results,
    // also on cancellation and timeout. Do not detach readers on those paths.
    #[cfg(windows)]
    let cleanup = child.0.stop_tree().map_err(|error| RunError::Wait(error.to_string()));
    #[cfg(not(windows))]
    let cleanup = if matches!(child.0.try_wait(), Ok(Some(_))) {
        Ok(())
    } else {
        child.0.kill().and_then(|_| child.0.wait().map(|_| ()))
            .map_err(|error| RunError::Wait(error.to_string()))
    };
    drop(child);
    let capture_deadline = Instant::now() + Duration::from_secs(3);
    let stdout = finish_capture(stdout_reader, capture_deadline);
    let stderr = finish_capture(stderr_reader, capture_deadline);
    cleanup?;
    let stdout = stdout?;
    let stderr = stderr?;
    let status = status?;
    if let Some(tracker) = observations.as_mut() {
        if let Some(notify) = observer.as_mut() {
            tracker.publish(&mut **notify);
        }
    }
    Ok(ProcessOutput { status, stdout, stderr })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const FIXTURE_MODE: &str = "CONVERTER_PROBE_TEST_FIXTURE";

    fn fixture_command(mode: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "process::tests::process_fixture", "--nocapture"])
            .env(FIXTURE_MODE, mode);
        command
    }

    #[test]
    fn process_fixture() {
        let Ok(mode) = std::env::var(FIXTURE_MODE) else {
            return;
        };

        match mode.as_str() {
            "large-output" => {
                std::io::stdout().write_all(&vec![b'O'; 200_000]).unwrap();
                std::io::stderr().write_all(&vec![b'E'; 200_000]).unwrap();
            }
            "live-progress" => {
                std::io::stderr().write_all(b"Duration: 00:00:01.00, start: 0\n").unwrap();
                std::io::stderr().flush().unwrap();
                std::io::stdout().write_all(
                    b"frame=25\nout_time_us=500000\nspeed=1.0x\nprogress=continue\n"
                ).unwrap();
                std::io::stdout().flush().unwrap();
                thread::sleep(Duration::from_secs(30));
            }
            "hang" => thread::sleep(Duration::from_secs(30)),
            "failure" => {
                std::io::stderr().write_all(b"intentional failure").unwrap();
                std::process::exit(7);
            }
            "arguments" => {
                for argument in std::env::args_os() {
                    println!("ARG={}", argument.to_string_lossy());
                }
            }
            _ => panic!("Unknown subprocess fixture"),
        }
    }

    #[test]
    fn output_is_bounded_while_both_pipes_are_drained() {
        // Completion smoke tests allow native fixture startup time; they are not
        // latency assertions. The dedicated 250-ms timeout test is unchanged.
        let output =
            run_bounded(fixture_command("large-output"), Duration::from_secs(60)).unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout.text.len(), MAX_STDOUT_BYTES);
        assert_eq!(output.stderr.text.len(), MAX_STDERR_BYTES);
        assert!(output.stdout.truncated);
        assert!(output.stderr.truncated);
    }

    #[test]
    fn unsuccessful_exit_preserves_status_and_diagnostics() {
        let output = run_bounded(fixture_command("failure"), Duration::from_secs(60)).unwrap();
        assert_eq!(output.status.code(), Some(7));
        assert!(output.stderr.text.contains("intentional failure"));
    }

    #[test]
    fn a_probe_that_does_not_exit_is_timed_out() {
        // Native process creation is not interruptible by the polling deadline.
        // Require the timeout outcome, not an unsupported total wall-clock bound.
        // A naturally completed 30-second fixture would return success, not TimedOut.
        let result = run_bounded(fixture_command("hang"), Duration::from_millis(250));
        assert!(matches!(result, Err(RunError::TimedOut)), "{result:?}");
    }

    #[test]
    fn arguments_are_not_interpreted_as_shell_commands() {
        let argument = "a path with spaces & symbols; $(not-a-command)";
        let mut command = fixture_command("arguments");
        command.args(["--skip", argument]);
        let output = run_bounded(command, Duration::from_secs(60)).unwrap();
        assert!(output.status.success());
        assert!(output.stdout.text.contains(&format!("ARG={argument}")));
    }

    #[test]
    fn observed_progress_arrives_before_exit_and_can_cancel_the_owned_process() {
        let cancelled = std::cell::Cell::new(false);
        let observed = std::cell::Cell::new(false);
        let result = run_bounded_cancellable_observed(
            fixture_command("live-progress"), Duration::from_secs(60),
            || cancelled.get(),
            |update| {
                if update.duration.is_some() && update.progress.output_time.is_some() {
                    assert_eq!(update.duration, Some(Duration::from_secs(1)));
                    assert_eq!(update.progress.frame, Some(25));
                    assert_eq!(update.progress.output_time, Some(Duration::from_millis(500)));
                    observed.set(true);
                    cancelled.set(true);
                }
            },
        );
        assert!(observed.get());
        assert!(matches!(result, Err(RunError::Cancelled)), "{result:?}");
    }

    #[test]
    fn zero_timeout_does_not_start_a_process() {
        let result = run_bounded(fixture_command("hang"), Duration::ZERO);
        assert!(matches!(result, Err(RunError::TimedOut)));
    }

    #[test]
    fn retention_limit_does_not_prevent_reading_to_eof() {
        let output = read_bounded(&b"abcdef"[..], 3).unwrap();
        assert_eq!(output.text, "abc");
        assert!(output.truncated);
    }
}