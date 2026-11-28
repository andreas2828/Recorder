use super::*;
use crate::process::CapturedOutput;

const GUID: &str = "{12345678-1234-5678-9ABC-123456789ABC}";
const ENDPOINT: &str = "{0.0.1.00000000}.{12345678-1234-5678-9abc-123456789abc}";

fn verified() -> VerifiedFfmpeg {
    let path = std::env::current_exe().unwrap();
    let version = "controlled audio fixture".to_owned();
    VerifiedFfmpeg { path, version, video_sync: crate::ffmpeg_compat::VideoSyncMode::FpsMode }
}

fn listing() -> String {
    format!(
        "[dshow @ fixture] \"Camera\" (video)\n\
         [dshow @ fixture] Alternative name \"camera-only\"\n\
         [dshow @ fixture] \"Microphone\" (audio)\n\
         [dshow @ fixture] Alternative name \"@device_cm_{}\\wave\"\n\
         [dshow @ fixture] \"Other input\" (audio)\n\
         [dshow @ fixture] Alternative name \"other-input\"\n",
        GUID.to_ascii_lowercase(),
    )
}

fn output(text: &str, truncated: bool) -> ProcessOutput {
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;
    #[cfg(not(windows))]
    use std::os::unix::process::ExitStatusExt;
    ProcessOutput {
        status: std::process::ExitStatus::from_raw(257),
        stderr: CapturedOutput { text: text.to_owned(), truncated },
        stdout: CapturedOutput { text: String::new(), truncated: false },
    }
}

#[test]
fn modern_inventory_excludes_video_and_preserves_alternative_identity() {
    let (devices, warnings) = parse_devices(&listing()).unwrap();
    assert_eq!(devices.len(), 2);
    assert!(warnings.is_empty());
    assert_eq!(devices[0].name, "Microphone");
    assert!(devices[0].id.starts_with("alt:"));
    assert!(devices[0].input_name.ends_with("\\wave"));
    assert!(!devices.iter().any(|device| device.input_name == "camera-only"));
}

#[test]
fn legacy_sections_and_unique_friendly_names_are_supported() {
    let text = "[dshow @ x] DirectShow video devices\n\
                [dshow @ x] \"Camera\"\n\
                [dshow @ x] Alternative name \"camera\"\n\
                [dshow @ x] DirectShow audio devices\n\
                [dshow @ x] \"Microphone\"\n\
                [dshow @ x] \"Line input\"\n\
                [dshow @ x] Alternative name \"line-id\"\n";
    let (devices, warnings) = parse_devices(text).unwrap();
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].id, "name:Microphone");
    assert_eq!(devices[1].id, "alt:line-id");
    assert!(warnings.is_empty());
}

#[test]
fn ambiguous_friendly_names_and_duplicate_alternative_identities_are_omitted() {
    let text = "\"Same\" (audio)\nAlternative name \"stable-id\"\n\"Same\" (audio)\n";
    let (devices, warnings) = parse_devices(text).unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].id, "alt:stable-id");
    assert_eq!(warnings.len(), 1);
    for text in [
        "\"Same\" (audio)\n\"Same\" (audio)\n",
        "\"One\" (audio)\nAlternative name \"shared\"\n\"Two\" (audio)\nAlternative name \"shared\"\n",
    ] {
        let (devices, warnings) = parse_devices(text).unwrap();
        assert!(devices.is_empty());
        assert_eq!(warnings.len(), 2);
    }
}

#[test]
fn inventory_limits_invalid_identities_and_unknown_output_fail_explicitly() {
    assert!(parse_devices("Unrecognized input format dshow").is_err());
    let many = (0..65).map(|i| format!("\"Input {i}\" (audio)\n")).collect::<String>();
    assert!(parse_devices(&many).unwrap_err().contains("64-input"));
    let invalid = (0..20).map(|_| "\"bad\tinput\" (audio)\n").collect::<String>();
    let (devices, warnings) = parse_devices(&invalid).unwrap();
    assert!(devices.is_empty());
    assert_eq!(warnings.len(), 8);
    assert!(parse_devices("\"\" (audio)").unwrap().0.is_empty());
    assert!(parse_devices(&format!("\"{}\" (audio)", "x".repeat(4097))).unwrap().0.is_empty());
    assert!(parse_devices("Could not enumerate audio devices").unwrap().0.is_empty());
    assert!(quoted_value("\"").is_none());
}

#[test]
fn source_tokens_preserve_literal_device_names_and_reject_unsupported_separators() {
    for input_name in [
        r"@device_cm_{33D9A762-90C8-11D0-BD43-00A0C911CE86}\wave_{11111111-2222-3333-4444-555555555555}",
        r#"Mic 'quoted' "USB"\input"#,
        "Microphone = USB & $(not-a-command)",
        " Microphone with surrounding spaces ",
    ] {
        let plan = AudioPlan::DirectShow {
            id: "fixture".to_owned(),
            name: "Display label".to_owned(),
            input_name: input_name.to_owned(),
        };
        assert_eq!(plan.label(), "Display label");
        let input = plan.ffmpeg_input().unwrap().unwrap();
        assert_eq!(input, OsString::from(format!("audio={input_name}")));

        // Inspect argv only: never open a microphone or run a shell in this test.
        let mut command = std::process::Command::new("ffmpeg.exe");
        command.args(["-f", "dshow", "-i"]).arg(&input);
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args.len(), 4);
        assert_eq!(args[3], input.as_os_str());
        assert_eq!(args[3].to_str().unwrap().strip_prefix("audio="), Some(input_name));
    }
    assert_eq!(AudioPlan::NoSound.ffmpeg_input().unwrap(), None);
    for input_name in [
        "", "line\nbreak", "nul\0byte", "Mic: USB", "Mic:video=desktop",
        r"Mic\:USB", "'Mic:USB'",
    ] {
        let plan = AudioPlan::DirectShow {
            id: "fixture".to_owned(),
            name: "fixture".to_owned(),
            input_name: input_name.to_owned(),
        };
        assert!(plan.ffmpeg_input().is_err(), "Unsupported identity: {input_name:?}");
    }
    let oversized = AudioPlan::DirectShow {
        id: "fixture".to_owned(),
        name: "fixture".to_owned(),
        input_name: "x".repeat(4097),
    };
    assert!(oversized.ffmpeg_input().is_err());
}

#[test]
fn discovery_uses_listing_only_and_accepts_its_expected_nonzero_exit() {
    let executable = verified();
    let report = discover_with(&executable, |command| {
        assert_eq!(command.get_program(), executable.path.as_os_str());
        let args: Vec<_> = command.get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(args, ["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"]);
        Ok(output(&listing(), false))
    }, || Ok(ENDPOINT.to_owned())).unwrap();
    assert_eq!(report.executable, executable);
    assert_eq!(report.default_endpoint.as_deref(), Some(ENDPOINT));
    assert!(report.default_error.is_none());
    assert_eq!(report.default_plan().unwrap(), report.devices[0].plan());
    assert!(report.device_plan("stale-id").is_err());
}

#[test]
fn unavailable_or_ambiguous_defaults_never_select_the_first_input() {
    for endpoint in [
        "metadata-without-guid",
        "{0.0.1.00000000}.{AAAAAAAA-AAAA-AAAA-AAAA-AAAAAAAAAAAA}",
    ] {
        let report = discover_with(&verified(), |_| Ok(output(&listing(), false)),
            || Ok(endpoint.to_owned())).unwrap();
        assert!(report.default_plan().is_err());
        assert!(report.default_device_id.is_none());
        assert_eq!(report.devices.len(), 2);
    }
    let ambiguous = format!(
        "\"One\" (audio)\nAlternative name \"first-{GUID}\"\n\
         \"Two\" (audio)\nAlternative name \"second-{GUID}\"\n"
    );
    let report = discover_with(&verified(), |_| Ok(output(&ambiguous, false)),
        || Ok(ENDPOINT.to_owned())).unwrap();
    assert!(report.default_plan().is_err());
    assert!(report.device_plan(&report.devices[1].id).is_ok());
    let report = discover_with(&verified(), |_| Ok(output(&listing(), false)),
        || Err("No default capture endpoint".to_owned())).unwrap();
    assert_eq!(report.default_plan().unwrap_err(), "No default capture endpoint");
}

#[test]
fn truncated_failed_and_relative_probes_cannot_publish_inventory() {
    assert!(discover_with(&verified(), |_| Ok(output(&listing(), true)),
        || panic!("must reject truncated inventory before endpoint lookup")).is_err());
    assert!(discover_with(&verified(), |_| {
        let mut result = output(&listing(), false);
        result.stdout.truncated = true;
        Ok(result)
    }, || panic!("must reject truncated stdout before endpoint lookup")).is_err());
    assert!(discover_with(&verified(), |_| Err("controlled timeout".to_owned()),
        || panic!("failed listing must not query endpoints")).is_err());
    let mut relative = verified();
    relative.path = "relative.exe".into();
    assert!(discover_with(&relative, |_| panic!("must not start relative executable"),
        || panic!("must not query endpoints")).is_err());
}

#[test]
fn endpoint_guid_requires_a_complete_well_formed_suffix() {
    assert_eq!(endpoint_guid(ENDPOINT).as_deref(), Some(GUID));
    for endpoint in ["", "{short}", "{12345678-1234-5678-9abc-123456789abz}",
        "{12345678-1234-5678-9abc-123456789abc}trailing"] {
        assert!(endpoint_guid(endpoint).is_none());
    }
}