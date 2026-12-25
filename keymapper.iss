; S198 Keymapper installer script
; Build: "C:\Users\Administrator\InnoSetup6\ISCC.exe" keymapper.iss

#define MyAppName "S198 Keymapper"
#define MyAppVersionFile FileOpen(AddBackslash(SourcePath) + "version.txt")
#if !MyAppVersionFile
  #error Cannot open version.txt for the release version
#endif
#define MyAppVersion Trim(FileRead(MyAppVersionFile))
#expr FileClose(MyAppVersionFile)
#define MyAppExe "keymapper.exe"
#define MyServiceName "wkb-service"

[Setup]
AppId={{7D2C4E19-9B63-4A8F-8E21-5C3A6F1B9D40}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=local
DefaultDirName={autopf}\S198Keymapper
DefaultGroupName={#MyAppName}
UninstallDisplayIcon={app}\{#MyAppExe}
Compression=lzma2/ultra
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
; The tray app treats WM_CLOSE as "hide to tray", so Restart Manager would wait
; ~60s before force-terminating it. Disabled: [Code] stops the app and service
; directly before file replacement instead.
CloseApplications=no
RestartApplications=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
OutputDir=dist
OutputBaseFilename=keymapper-Setup-{#MyAppVersion}
VersionInfoVersion={#MyAppVersion}
VersionInfoDescription={#MyAppName} Installer
SetupIconFile=icon.ico

[Languages]
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[Tasks]
Name: "autostart"; Description: "开机自动启动（静默到托盘）"; GroupDescription: "附加选项:"; Flags: unchecked
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加选项:"
Name: "runnow"; Description: "安装完成后立即启动"; GroupDescription: "附加选项:"

[Files]
Source: "keymapper\target\release\{#MyAppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "keymapper\vendor\wkb\*"; DestDir: "{app}\wkb"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"; IconFilename: "{app}\{#MyAppExe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"; IconFilename: "{app}\{#MyAppExe}"; Tasks: desktopicon

[Registry]
; Use the same HKCU Run value as the app's own autostart toggle so they stay in sync.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "S198Keymapper"; ValueData: """{app}\{#MyAppExe}"" --tray"; Tasks: autostart

[Run]
; Installer already has admin rights: register the bundled wkb-service without a second UAC prompt.
Filename: "{app}\{#MyAppExe}"; Parameters: "--install-service"; Flags: runhidden waituntilterminated; StatusMsg: "正在安装 S198 键盘服务..."
; runasoriginaluser: the app must come back with the user's normal token, not elevated.
Filename: "{app}\{#MyAppExe}"; Description: "启动 {#MyAppName}"; Tasks: runnow; Flags: nowait postinstall runasoriginaluser

[UninstallRun]
Filename: "{sys}\sc.exe"; Parameters: "stop {#MyServiceName}"; Flags: runhidden; RunOnceId: "StopWkbSvc"
Filename: "{sys}\sc.exe"; Parameters: "delete {#MyServiceName}"; Flags: runhidden; RunOnceId: "DeleteWkbSvc"

[Code]
// Terminate the tray app and stop the service before file replacement.
// Restart Manager cannot shut down a service and would wait ~60s on the tray
// app's WM_CLOSE-to-hide behavior; [Run] --install-service starts both again.
procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
begin
  if CurStep = ssInstall then
  begin
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#MyAppExe}', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Exec(ExpandConstant('{sys}\sc.exe'), 'stop {#MyServiceName}', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;
