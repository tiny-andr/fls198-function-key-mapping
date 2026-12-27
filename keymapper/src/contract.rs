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
            "OutputBaseFilename=keymapper-Setup-v{#AppVersion}-win-x64".to_string(),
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
        // AppVersion has no fallback in the script: a direct ISCC run without /DAppVersion must fail.
        assert!(!iss.contains("#define AppVersion \""), "keymapper.iss must not define a fallback AppVersion");
        let direct_lines: Vec<&str> = iss.lines().map(str::trim).collect();
        let guard = direct_lines.windows(3).any(|w| {
            w[0] == "#ifndef AppVersion" && w[1].starts_with("#error ") && w[2] == "#endif"
        });
        assert!(guard, "AppVersion must be guarded by #ifndef / #error / #endif");
        let error_line = direct_lines
            .iter()
            .find(|l| l.starts_with("#error ") && l.contains("AppVersion"))
            .expect("#error for missing AppVersion");
        assert!(error_line.contains("build.ps1") && error_line.contains("/DAppVersion"), "the #error must point to build.ps1 /DAppVersion: {error_line}");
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

    /// Release asset naming is a cross-file contract: one product identifier, one
    /// version source, and a literal `v` prefix on the version in every file name.
    #[test]
    fn release_asset_naming_is_consistent_and_versioned() {
        let version = env!("CARGO_PKG_VERSION");
        let expected_name = crate::update::asset_file_name(version);
        assert_eq!(expected_name, format!("keymapper-Setup-v{version}-win-x64.exe"));
        let expected_url = crate::update::asset_download_url(version);
        assert_eq!(
            expected_url,
            format!("https://github.com/tiny-andr/fls198-function-key-mapping/releases/download/v{version}/{expected_name}")
        );

        // build.ps1: the only name template; {0} is filled from Cargo.toml [package] version.
        let build = include_str!("../../build.ps1");
        let build_template = "keymapper-Setup-v{0}-win-x64.exe";
        assert!(build.contains(&format!("$installerName = '{build_template}'")), "build.ps1 installer template drifted");
        assert_eq!(build_template.replace("{0}", version), expected_name);
        assert!(build.contains("keymapper\\Cargo.toml"), "build.ps1 must read the version from Cargo.toml");
        assert!(build.contains(r#"/DAppVersion=$version"#), "build.ps1 must pass the Cargo.toml version to ISCC as /DAppVersion");
        assert!(
            build.contains(&format!("$updateBaseUrl = '{}'", crate::update::RELEASE_DOWNLOAD_BASE)),
            "build.ps1 update base URL drifted from the updater"
        );
        assert!(
            build.contains(r#"$assetUrl = "$updateBaseUrl/v$version/$expectedName""#),
            "manifest URL must use the v-prefixed tag and the derived asset name"
        );

        // keymapper.iss: Inno appends .exe; {#AppVersion} is the bare version from /DAppVersion.
        let iss = include_str!("../../keymapper.iss").trim_start_matches('\u{feff}');
        assert!(iss.contains("OutputBaseFilename=keymapper-Setup-v{#AppVersion}-win-x64"));
        assert_eq!(
            format!("OutputBaseFilename=keymapper-Setup-v{version}-win-x64"),
            "OutputBaseFilename=keymapper-Setup-v{#AppVersion}-win-x64".replace("{#AppVersion}", version)
        );

        // release/latest.json is regenerated by build.ps1 from the final installer bytes.
        let manifest_text = include_str!("../../release/latest.json").trim_start_matches('\u{feff}');
        let root = crate::config::parse_json(manifest_text).expect("release/latest.json must be valid JSON");
        assert_eq!(root.get("version").and_then(|v| v.as_str()), Some(version));
        let assets = root.get("assets").and_then(|v| v.as_arr()).expect("release manifest assets");
        assert_eq!(assets.len(), 1, "the Windows x64 installer is the only release asset");
        let asset = &assets[0];
        assert_eq!(asset.get("platform").and_then(|v| v.as_str()), Some("windows"));
        assert_eq!(asset.get("arch").and_then(|v| v.as_str()), Some("x64"));
        assert_eq!(asset.get("name").and_then(|v| v.as_str()), Some(expected_name.as_str()));
        assert_eq!(asset.get("url").and_then(|v| v.as_str()), Some(expected_url.as_str()));

        // README documents the same on-disk name pattern.
        let readme = include_str!("../../README.md");
        assert!(readme.contains("keymapper-Setup-v<版本>-win-x64.exe"), "README must document the v-prefixed installer name");

        // No source may still spell the legacy installer name without the `v` prefix.
        let legacy_prefix = format!("keymapper-Setup-{version}-");
        for (label, text) in [
            ("build.ps1", build),
            ("keymapper.iss", iss),
            ("README.md", readme),
            ("release/latest.json", manifest_text),
            ("keymapper/src/update.rs", include_str!("update.rs")),
            ("keymapper/src/contract.rs", include_str!("contract.rs")),
        ] {
            assert!(!text.contains(&legacy_prefix), "{label} still references the legacy installer name prefix {legacy_prefix:?}");
        }
    }
}
