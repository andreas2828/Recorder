use std::io;
use std::process::{Child, Command};

/// Owns a long-running child and its process-tree containment.
/// Windows children cannot execute application code before job assignment.
pub struct ContainedChild {
    pub child: Child,
    #[cfg(windows)]
    job: Option<windows::Job>,
}

impl ContainedChild {
    pub fn spawn(mut command: Command) -> io::Result<Self> {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};

            let job = windows::Job::new()?;
            command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
            let child = command.spawn()?;
            let contained = Self { child, job: Some(job) };
            // Every error below drops the still-suspended child and its job.
            contained.job.as_ref().unwrap().assign(contained.child.as_raw_handle())?;
            windows::resume_primary_thread(contained.child.id())?;
            Ok(contained)
        }
        #[cfg(not(windows))]
        {
            let _ = &mut command;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Long-running media jobs require Windows process-tree containment",
            ))
        }
    }

    /// Close the kill-on-close job even after a successful parent exit:
    /// descendants must not retain output handles or diagnostic pipes.
    pub fn stop_tree(&mut self) -> io::Result<()> {
        #[cfg(windows)]
        {
            self.job.take();
        }
        if self.child.try_wait()?.is_none() {
            // Job closure normally terminates the child. kill is a fallback and
            // also protects cleanup after a failed assignment.
            if let Err(error) = self.child.kill() {
                if self.child.try_wait()?.is_none() {
                    return Err(error);
                }
            }
        }
        self.child.wait()?;
        Ok(())
    }
}

impl std::ops::Deref for ContainedChild {
    type Target = Child;

    fn deref(&self) -> &Self::Target {
        &self.child
    }
}

impl std::ops::DerefMut for ContainedChild {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.child
    }
}

impl Drop for ContainedChild {
    fn drop(&mut self) {
        let _ = self.stop_tree();
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::io;
    use std::mem::{size_of, zeroed};
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, THREADENTRY32,
        TH32CS_SNAPTHREAD,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    };

    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // All constructors reject null and INVALID_HANDLE_VALUE.
            unsafe { CloseHandle(self.0); }
        }
    }

    pub(super) struct Job(Handle);

    impl Job {
        pub(super) fn new() -> io::Result<Self> {
            // Anonymous, non-inheritable job. No breakaway permission is enabled.
            let handle = unsafe { CreateJobObjectW(null(), null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Self(Handle(handle));
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let result = unsafe {
                SetInformationJobObject(
                    job.0.0,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const c_void,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if result == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }

        pub(super) fn assign(&self, process: *mut c_void) -> io::Result<()> {
            if unsafe { AssignProcessToJobObject(self.0.0, process) } == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Cannot contain media process: {}", io::Error::last_os_error()),
                ));
            }
            Ok(())
        }
    }

    pub(super) fn resume_primary_thread(process_id: u32) -> io::Result<()> {
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = Handle(raw);
        let mut entry: THREADENTRY32 = unsafe { zeroed() };
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut available = unsafe { Thread32First(snapshot.0, &mut entry) };
        while available != 0 {
            if entry.th32OwnerProcessID == process_id {
                let raw_thread = unsafe {
                    OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID)
                };
                if raw_thread.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let thread = Handle(raw_thread);
                let previous_count = unsafe { ResumeThread(thread.0) };
                if previous_count == u32::MAX {
                    return Err(io::Error::last_os_error());
                }
                if previous_count == 1 {
                    return Ok(());
                }
                if previous_count > 1 {
                    return Err(io::Error::new(
                        io::ErrorKind::Other,
                        "Media process thread remains suspended by another owner",
                    ));
                }
                // A zero count means this was not the suspended initial thread.
                // Other threads may already exist because of process instrumentation.
                // Keep searching instead of leaving the actual encoder suspended.
            }
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            available = unsafe { Thread32Next(snapshot.0, &mut entry) };
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Cannot locate suspended media process primary thread",
        ))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Stdio;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };

    const MODE: &str = "CONVERTER_CONTAINMENT_FIXTURE";
    const MARKER: &str = "CONVERTER_CONTAINMENT_MARKER";
    static NEXT_MARKER: AtomicU64 = AtomicU64::new(0);

    fn fixture_command(mode: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "platform::tests::containment_fixture", "--nocapture"])
            .env(MODE, mode)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    #[test]
    fn containment_fixture() {
        let Ok(mode) = std::env::var(MODE) else { return };
        match mode.as_str() {
            "exit" => return,
            "descendant" => thread::sleep(Duration::from_secs(15)),
            "tree" => {
                let mut descendant = fixture_command("descendant").spawn().unwrap();
                fs::write(std::env::var_os(MARKER).unwrap(), descendant.id().to_string()).unwrap();
                let _ = descendant.wait();
            }
            _ => thread::sleep(Duration::from_secs(15)),
        }
    }

    #[test]
    fn contained_child_can_exit_successfully() {
        let mut process = ContainedChild::spawn(fixture_command("exit")).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = process.child.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            assert!(Instant::now() < deadline, "Contained fixture did not resume");
            thread::sleep(Duration::from_millis(10));
        }
        process.stop_tree().unwrap();
    }

    #[test]
    fn stopping_a_contained_child_reaps_it() {
        let mut process = ContainedChild::spawn(fixture_command("hang")).unwrap();
        process.stop_tree().unwrap();
        assert!(process.child.try_wait().unwrap().is_some());
        process.stop_tree().unwrap();
    }

    #[test]
    fn missing_executable_does_not_start_a_process() {
        let command = Command::new(
            std::env::temp_dir().join("converter-nonexistent-executable-7d8ea7.exe"),
        );
        assert!(ContainedChild::spawn(command).is_err());
    }

    #[test]
    fn dropping_containment_terminates_descendants() {
        let sequence = NEXT_MARKER.fetch_add(1, Ordering::Relaxed);
        let marker = std::env::temp_dir().join(format!(
            "converter-containment-{}-{sequence}.txt", std::process::id(),
        ));
        let _ = fs::remove_file(&marker);
        let mut command = fixture_command("tree");
        command.env(MARKER, &marker);
        let process = ContainedChild::spawn(command).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let pid = loop {
            if let Ok(text) = fs::read_to_string(&marker) {
                if let Ok(pid) = text.parse::<u32>() {
                    break pid;
                }
            }
            assert!(Instant::now() < deadline, "Descendant fixture did not start");
            thread::sleep(Duration::from_millis(10));
        };
        let descendant = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        assert!(!descendant.is_null());
        drop(process);
        let result = unsafe { WaitForSingleObject(descendant, 5000) };
        unsafe { CloseHandle(descendant); }
        let _ = fs::remove_file(&marker);
        assert_eq!(result, WAIT_OBJECT_0, "A descendant escaped job cleanup");
    }
}