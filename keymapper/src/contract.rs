//! Shared runtime contracts between the application and `keymapper.iss`.
//!
//! The installer tests below read the installer script text so a rename on either
//! side fails the normal test run instead of silently breaking upgrade/uninstall.

#[allow(dead_code)]
pub const APP_NAME: &str = "S198 Keymapper";
#[allow(dead_code)]
pub const APP_PUBLISHER: &str = "tiny-andr";
#[allow(dead_code)]
pub const APP_EXE_NAME: &str = "keymapper.exe";
/// Stable top-level anchor window. Tray residency only hides it; it lives until exit.
pub const APP_WINDOW_CLASS: &str = "S198KeymapperWnd";
/// Held by the GUI for its whole process lifetime. Also used by single-instance detection.
pub const APP_LIVENESS_MUTEX: &str = "Local\\S198Keymapper.Single";
/// Private `WM_APP + 64` message posted by Setup to request a graceful exit.
pub const WM_APP_GRACEFUL_EXIT: u32 = crate::win::WM_APP + 0x40;
/// Name used by the HKCU Run entry (also removed on uninstall).
pub const RUN_VALUE_NAME: &str = "S198Keymapper";
#[allow(dead_code)]
pub const AUTOSTART_RUN_VALUE: &str = RUN_VALUE_NAME;
pub const AUTOSTART_ARG: &str = "--tray";

/// Parameters for the app-initiated silent upgrade. Setup waits for our PID and
/// relaunches the new version only when `/RELAUNCH=1` is present.
pub fn upgrade_installer_args(pid: u32) -> String {
    format!("/SILENT /NORESTART /WAITPID={} /RELAUNCH=1", pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_has_single_source() {
        assert_eq!(env!("CARGO_PKG_VERSION"), crate::update::APP_VERSION);
        assert!(crate::update::APP_VERSION.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())));
    }

    #[test]
    fn exit_message_is_private_wm_app_range() {
        assert_eq!(WM_APP_GRACEFUL_EXIT, 0x8040);
        assert!(WM_APP_GRACEFUL_EXIT >= 0x8000);
        // Existing UI messages use WM_APP+1..+5, which must not collide.
        assert!(WM_APP_GRACEFUL_EXIT > crate::win::WM_APP + 5);
    }

    #[test]
    fn upgrade_parameters_match_setup_contract() {
        let args = upgrade_installer_args(4321);
        assert_eq!(args, "/SILENT /NORESTART /WAITPID=4321 /RELAUNCH=1");
    }

    #[test]
    fn installer_script_matches_runtime_contract() {
        let iss = include_str!("../../keymapper.iss").trim_start_matches('\u{feff}');
        let must_have = [
            format!("#define AppWindowClass \"{}\"", APP_WINDOW_CLASS),
            format!("#define AppLivenessMutex \"{}\"", APP_LIVENESS_MUTEX),
            "#define AppExitMessage \"$8040\"".to_string(),
            format!("#define AppName \"{}\"", APP_NAME),
            format!("#define AppExeName \"{}\"", APP_EXE_NAME),
            format!("#define AppVersion \"{}\"", env!("CARGO_PKG_VERSION")),
            format!("#define AutostartValueName \"{}\"", RUN_VALUE_NAME),
            "AppId={#AppId}".to_string(),
            "7D2C4E19-9B63-4A8F-8E21-5C3A6F1B9D40".to_string(),
            "DefaultDirName={autopf}\\S198Keymapper".to_string(),
            "PrivilegesRequired=admin".to_string(),
            "UsedUserAreasWarning=no".to_string(),
            "AllowUNCPath=no".to_string(),
            "CloseApplications=no".to_string(),
            "RestartApplications=no".to_string(),
            "ArchitecturesAllowed=x64compatible".to_string(),
            "ArchitecturesInstallIn64BitMode=x64compatible".to_string(),
            "OutputBaseFilename=keymapper-Setup-{#AppVersion}-win-x64".to_string(),
            "uninsdeletevalue".to_string(),
            "StartupApproved\\Run".to_string(),
            "postinstall skipifsilent".to_string(),
            "Check: RelaunchRequested".to_string(),
            "function AskAppToExit(TimeoutMs: DWORD): Boolean;".to_string(),
            "function TerminateInstalledProcesses: Boolean;".to_string(),
            "procedure CurUninstallStepChanged(UninstallStep: TUninstallStep);".to_string(),
            "Result := True;".to_string(),
        ];
        for needle in must_have {
            assert!(iss.contains(&needle), "keymapper.iss is missing contract fragment: {needle}");
        }
        for forbidden in ["taskkill", "Stop-Process", "Flags: unchecked;", "Flags: unchecked }"] {
            assert!(!iss.contains(forbidden), "keymapper.iss must not contain: {forbidden}");
        }
        assert!(iss.contains(&format!("#define AppPublisher \"{}\"", APP_PUBLISHER)));
        // Autostart is opt-in; desktop shortcut is checked by default.
        let autostart_line = iss.lines().find(|l| l.contains("Name: \"autostart\"")).expect("autostart task");
        assert!(autostart_line.contains("Flags: unchecked"), "autostart must be unchecked by default");
        let desktop_line = iss.lines().find(|l| l.contains("Name: \"desktopicon\"")).expect("desktopicon task");
        assert!(!desktop_line.contains("unchecked"), "desktopicon must be checked by default");
        // Only the uninstall path is allowed to contain the force-terminate API.
        let terminate_calls = iss
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                t.contains("WinTerminateProcess(") && !t.starts_with("function ") && !t.starts_with("external ")
            })
            .count();
        assert_eq!(terminate_calls, 1, "force termination must exist only in the uninstall cleanup");
        assert!(!iss.lines().any(|l| l.trim_start().starts_with("AppMutex=")), "AppMutex must not replace setup/uninstall handling");
    }
}
