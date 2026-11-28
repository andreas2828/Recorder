#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalStamp {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

impl LocalStamp {
    pub fn validate(self) -> Result<Self, String> {
        let leap = self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0);
        let days = match self.month {
            2 => if leap { 29 } else { 28 },
            4 | 6 | 9 | 11 => 30,
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            _ => 0,
        };
        if self.year == 0 || self.year > 9999 || self.day == 0 || self.day > days
            || self.hour > 23 || self.minute > 59 || self.second > 59
        {
            return Err("Cannot construct a recording name from an invalid local timestamp".to_owned());
        }
        Ok(self)
    }
}

pub fn local_stamp() -> Result<LocalStamp, String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let mut time: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut time); }
        LocalStamp {
            year: time.wYear, month: time.wMonth, day: time.wDay,
            hour: time.wHour, minute: time.wMinute, second: time.wSecond,
        }.validate()
    }
    #[cfg(not(windows))]
    {
        Err("Native local recording timestamps require Windows".to_owned())
    }
}

fn sanitized_name(name: &str) -> String {
    let mut result = String::new();
    let mut units = 0;
    for character in name.chars() {
        let character = if character.is_control() || "<>:\"/\\|?*".contains(character) {
            '_'
        } else {
            character
        };
        if units + character.len_utf16() > 64 {
            break;
        }
        result.push(character);
        units += character.len_utf16();
    }
    result.trim_matches(|character: char| character == '.' || character == '_' || character.is_whitespace())
        .to_owned()
}

pub fn recording_basename(window_name: Option<&str>, stamp: LocalStamp) -> Result<String, String> {
    let stamp = stamp.validate()?;
    let name = window_name.map(sanitized_name).filter(|name| !name.is_empty());
    let prefix = name.map(|name| format!("{name}-")).unwrap_or_default();
    Ok(format!(
        "Recording-{prefix}{:04}-{:02}-{:02}-{:02}{:02}{:02}.mp4",
        stamp.year, stamp.month, stamp.day, stamp.hour, stamp.minute, stamp.second,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp() -> LocalStamp {
        LocalStamp { year: 2026, month: 11, day: 6, hour: 23, minute: 18, second: 0 }
    }

    #[test]
    fn filenames_have_the_expected_optional_window_prefix_and_local_timestamp() {
        assert_eq!(recording_basename(Some("Notepad"), stamp()).unwrap(),
            "Recording-Notepad-2026-11-06-231800.mp4");
        assert_eq!(recording_basename(None, stamp()).unwrap(),
            "Recording-2026-11-06-231800.mp4");
    }

    #[test]
    fn window_names_cannot_introduce_paths_controls_or_windows_filename_metacharacters() {
        let name = recording_basename(Some("..\\bad/name:\"?*\n.."), stamp()).unwrap();
        assert!(name.starts_with("Recording-bad_name-"));
        assert!(!name.chars().any(|character| character.is_control() || "<>:\"/\\|?*".contains(character)));
        assert_eq!(recording_basename(Some("... /\\ ..."), stamp()).unwrap(),
            "Recording-2026-11-06-231800.mp4");
    }

    #[test]
    fn unicode_truncation_preserves_codepoints_and_limits_windows_name_units() {
        let name = sanitized_name(&"😀".repeat(100));
        assert_eq!(name.encode_utf16().count(), 64);
        assert_eq!(name.chars().count(), 32);
        let filename = recording_basename(Some("CON"), stamp()).unwrap();
        assert!(filename.starts_with("Recording-CON-"));
    }

    #[test]
    fn invalid_dates_and_times_are_rejected() {
        let mut time = stamp();
        time.month = 2;
        time.day = 30;
        assert!(time.validate().is_err());
        time.day = 29;
        time.year = 2024;
        assert!(time.validate().is_ok());
        time.year = 1900;
        assert!(time.validate().is_err());
        time.year = 2000;
        assert!(time.validate().is_ok());
        time.second = 60;
        assert!(time.validate().is_err());
    }
}