use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

#[derive(Default)]
pub struct FolderPicker {
    pending: Option<Receiver<Option<PathBuf>>>,
}

impl FolderPicker {
    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn browse(&mut self) -> Result<(), String> {
        if self.is_busy() {
            return Err("Folder selection is already open".to_owned());
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new().name("recording-folder-picker".to_owned()).spawn(move || {
            let selected = rfd::FileDialog::new().set_title("Save recordings to").pick_folder();
            let _ = sender.send(selected);
        }).map_err(|error| format!("Cannot open folder selection: {error}"))?;
        self.pending = Some(receiver);
        Ok(())
    }

    /// Cancellation returns None; the caller retains its preceding selection.
    pub fn poll(&mut self) -> Result<Option<PathBuf>, String> {
        let Some(receiver) = &self.pending else { return Ok(None); };
        match receiver.try_recv() {
            Ok(selected) => {
                self.pending = None;
                Ok(selected)
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                Err("Folder selection closed without a result".to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_selection_is_nonblocking_and_returns_only_the_chosen_path() {
        let (sender, receiver) = mpsc::sync_channel(1);
        let mut picker = FolderPicker { pending: Some(receiver) };
        assert!(picker.poll().unwrap().is_none());
        assert!(picker.is_busy());
        assert!(picker.browse().is_err());
        let path = std::env::temp_dir().join("chosen-recording-folder");
        sender.send(Some(path.clone())).unwrap();
        assert_eq!(picker.poll().unwrap(), Some(path));
        assert!(!picker.is_busy());
    }

    #[test]
    fn cancellation_and_disconnection_clear_pending_without_creating_a_folder() {
        let (sender, receiver) = mpsc::sync_channel(1);
        let mut picker = FolderPicker { pending: Some(receiver) };
        sender.send(None).unwrap();
        assert!(picker.poll().unwrap().is_none());
        assert!(!picker.is_busy());
        let (sender, receiver) = mpsc::sync_channel(1);
        let mut picker = FolderPicker { pending: Some(receiver) };
        drop(sender);
        assert!(picker.poll().unwrap_err().contains("closed without a result"));
        assert!(!picker.is_busy());
    }
}