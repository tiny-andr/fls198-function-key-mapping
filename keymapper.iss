; ============================================================================
; S198 Keymapper installer (Inno Setup 6.x, per-machine because it registers the
; bundled LocalSystem keyboard service wkb-service under {app}\wkb).
;
; Build with PowerShell 7:  pwsh -NoProfile -File build.ps1 [-Iscc <ISCC.exe>]
; The version comes from keymapper/Cargo.toml and is passed as /DAppVersion=.
;
; Two different process policies on purpose:
;   Setup install/upgrade: wait for /WAITPID (self-upgrade) or post the private
;     graceful-exit message and wait for the process object; timeout aborts and
;     never force-terminates the app.
;   Uninstall (after user confirmation): stop the service, terminate every process
;     whose image lives under {app}, wait for each to be signaled, then let Inno
;     delete installed files. Failure aborts uninstall before any file is removed.
; ============================================================================

#define AppId "{{7D2C4E19-9B63-4A8F-8E21-5C3A6F1B9D40}"
#define AppName "S198 Keymapper"
; AppVersion has NO fallback: the release script must pass /DAppVersion=<x.y.z>
; from keymapper/Cargo.toml. Compiling this script directly fails here.
#ifndef AppVersion
  #error AppVersion is not defined. Build through build.ps1, which passes /DAppVersion=<version> from keymapper/Cargo.toml.
#endif
#define AppExeName "keymapper.exe"
#define AppPublisher "tiny-andr"
#define AppUrl "https://github.com/tiny-andr/fls198-function-key-mapping"
#define AppWindowClass "S198KeymapperWnd"
#define AppLivenessMutex "Local\S198Keymapper.Single"
#define AppExitMessage "$8040"
#define AutostartValueName "S198Keymapper"

[Setup]
AppId={#AppId}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}
AppUpdatesURL={#AppUrl}
VersionInfoVersion={#AppVersion}.0
VersionInfoProductVersion={#AppVersion}
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} Installer
VersionInfoProductName={#AppName}
; Per-machine install is intentional: the bundled wkb-service is a LocalSystem
; Windows service. The app deliberately does not self-elevate at runtime; only
; its explicit --install-service helper is launched elevated by the app.
DefaultDirName={autopf}\S198Keymapper
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=admin
UsedUserAreasWarning=no
AllowUNCPath=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
; Setup owns exit handling through [Code]; Restart Manager would send WM_CLOSE,
; which the tray app interprets as hide-to-tray. Turning these on would also
; have no effect on Inno's uninstaller.
CloseApplications=no
RestartApplications=no
OutputDir=dist
; Release asset name <product>-v<version>-win-x64.exe; the `v` is literal and not part of AppVersion.
OutputBaseFilename=keymapper-Setup-v{#AppVersion}-win-x64
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
; The application UI is Simplified Chinese only, so one installer language is enough.
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[CustomMessages]
chinesesimplified.AutostartTask=开机自动启动（静默到托盘）
chinesesimplified.WaitForExitFailed=旧版本程序没有在限定时间内退出，安装已取消，尚未改动任何程序文件。请先正常退出程序（包括托盘图标）后重新运行安装。
chinesesimplified.AppMustExit=程序没有及时退出，安装已取消，尚未改动任何程序文件。请先退出程序（包括托盘图标）或结束卡死的实例，然后重新运行安装。
chinesesimplified.ServiceStopFailed=内置的 S198 键盘服务（wkb-service）未能在限定时间内停止，安装已取消，尚未改动任何程序文件。请稍后重试，或重启 Windows 后再安装。
chinesesimplified.ServiceInstallFailed=程序文件已复制，但内置的 S198 键盘服务安装或启动失败。请重启 Windows 后重新运行安装程序；若仍失败，请查看应用日志。
chinesesimplified.UninstallServiceStopFailed=无法停止内置的 S198 键盘服务，卸载已取消，尚未删除任何程序文件。请稍后重试，或重启 Windows 后再卸载。
chinesesimplified.UninstallServiceFailed=无法从服务管理器删除内置的 S198 键盘服务，卸载已取消，尚未删除任何程序文件。
chinesesimplified.UninstallKillFailed=无法结束仍在从安装目录运行的程序，卸载已取消，尚未删除任何程序文件或卸载登记。

[Tasks]
; Desktop shortcut: checked by default, the user may opt out.
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
; Start with Windows: opt-in only, unchecked by default.
Name: "autostart"; Description: "{cm:AutostartTask}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; Program files only. Every uncommented payload file is removed by the uninstaller
; once the processes using it have ended. No pdb, zip, caches or temp folders.
Source: "keymapper\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "keymapper\vendor\wkb\wkbsvc.exe"; DestDir: "{app}\wkb"; Flags: ignoreversion
Source: "keymapper\vendor\wkb\wkbsvc.config"; DestDir: "{app}\wkb"; Flags: ignoreversion
Source: "keymapper\vendor\wkb\msvcr100.dll"; DestDir: "{app}\wkb"; Flags: ignoreversion
Source: "keymapper\vendor\wkb\msvcp100.dll"; DestDir: "{app}\wkb"; Flags: ignoreversion

[InstallDelete]
; No retired payload files are known for earlier releases of this app.

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Registry]
; Same HKCU Run value and arguments as the app's own autostart toggle. The value
; name is removed by uninstall together with any StartupApproved\Run state.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AutostartValueName}"; ValueData: """{app}\{#AppExeName}"" --tray"; Tasks: autostart; Flags: uninsdeletevalue

[Run]
; Finish-page launch: checked by default in the interactive wizard, skipped for
; silent installs. runasoriginaluser returns the GUI to the user's normal token
; instead of leaving it elevated.
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent runasoriginaluser
; Silent self-upgrade relaunch: only when the caller explicitly passed /RELAUNCH=1.
; Plain silent installs have no /RELAUNCH and therefore do not auto-start.
Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; Flags: nowait runasoriginaluser; Check: RelaunchRequested

[UninstallDelete]
; Exact legacy file written into {app} by old elevated --install-service runs.
; The new app never writes it here. User configuration under %APPDATA% is preserved.
Type: files; Name: "{app}\service-install.result"

[Code]
type
  { PROCESSENTRY32W as laid out in Inno's 32-bit engine. szExeFile is kept so
    SizeOf matches; cleanup identifies processes by full image path. }
  TProcessEntry32W = record
    dwSize: DWORD;
    cntUsage: DWORD;
    th32ProcessID: DWORD;
    th32DefaultHeapID: DWORD;
    th32ModuleID: DWORD;
    cntThreads: DWORD;
    th32ParentProcessID: DWORD;
    pcPriClassBase: Longint;
    dwFlags: DWORD;
    szExeFile: array[0..259] of Char;
  end;
  TServiceStatus = record
    dwServiceType: DWORD;
    dwCurrentState: DWORD;
    dwControlsAccepted: DWORD;
    dwWin32ExitCode: DWORD;
    dwServiceSpecificExitCode: DWORD;
    dwCheckPoint: DWORD;
    dwWaitHint: DWORD;
  end;

const
  WM_GRACEFUL_EXIT = {#AppExitMessage};
  PROCESS_SYNCHRONIZE = $00100000;
  PROCESS_TERMINATE = $0001;
  PROCESS_QUERY_LIMITED_INFORMATION = $1000;
  TH32CS_SNAPPROCESS = $00000002;
  INVALID_HANDLE_VALUE = $FFFFFFFF;
  MAX_EXE_PATH = 1024;
  WAIT_SIGNALED = 0;
  ERROR_INVALID_PARAMETER = 87;
  { Setup waits for the process that launched it during a self-upgrade. }
  SELF_UPDATE_WAIT_MS = 120000;
  { Manual install waits after asking the app to exit gracefully. }
  INTERACTIVE_EXIT_WAIT_MS = 30000;
  { Uninstaller waits for each terminated process to be signaled. }
  KILL_WAIT_MS = 10000;
  { Bundled service control (wkb-service is part of this product's design). }
  SERVICE_NAME = 'wkb-service';
  SC_MANAGER_CONNECT = $0001;
  SERVICE_QUERY_STATUS = $0004;
  SERVICE_STOP = $0020;
  DELETE_SERVICE = $00010000;
  SERVICE_CONTROL_STOP = 1;
  SERVICE_STOPPED = 1;
  SERVICE_STOP_PENDING = 3;
  ERROR_SERVICE_DOES_NOT_EXIST = 1060;
  BUNDLED_HELPER_EXE = 'wkbsvc.exe';

function WinOpenProcess(DesiredAccess: DWORD; InheritHandle: BOOL; ProcessId: DWORD): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function WinTerminateProcess(Process: THandle; ExitCode: DWORD): BOOL;
  external 'TerminateProcess@kernel32.dll stdcall';
function WinGetCurrentProcessId: DWORD;
  external 'GetCurrentProcessId@kernel32.dll stdcall';
function WinCreateToolhelp32Snapshot(Flags, ProcessId: DWORD): DWORD;
  external 'CreateToolhelp32Snapshot@kernel32.dll stdcall';
function WinProcess32First(Snapshot: DWORD; var Entry: TProcessEntry32W): BOOL;
  external 'Process32FirstW@kernel32.dll stdcall';
function WinProcess32Next(Snapshot: DWORD; var Entry: TProcessEntry32W): BOOL;
  external 'Process32NextW@kernel32.dll stdcall';
function WinQueryFullProcessImageName(Process: THandle; Flags: DWORD; ExeName: String; var Size: DWORD): BOOL;
  external 'QueryFullProcessImageNameW@kernel32.dll stdcall';
function WinWaitForSingleObject(Handle: THandle; Milliseconds: DWORD): DWORD;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function WinCloseHandle(Handle: THandle): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';
function WinPostMessage(Window: HWND; Msg: UINT; WParam: Longint; LParam: Longint): BOOL;
  external 'PostMessageW@user32.dll stdcall';
function WinThreadProcessId(Window: HWND; var ProcessId: DWORD): DWORD;
  external 'GetWindowThreadProcessId@user32.dll stdcall';
function WinGetLastError: DWORD;
  external 'GetLastError@kernel32.dll stdcall';
function WinOpenSCManager(Machine, Database: String; Access: DWORD): THandle;
  external 'OpenSCManagerW@advapi32.dll stdcall';
function WinOpenService(Manager: THandle; Name: String; Access: DWORD): THandle;
  external 'OpenServiceW@advapi32.dll stdcall';
function WinQueryServiceStatus(Service: THandle; var Status: TServiceStatus): BOOL;
  external 'QueryServiceStatus@advapi32.dll stdcall';
function WinControlService(Service: THandle; Control: DWORD; var Status: TServiceStatus): BOOL;
  external 'ControlService@advapi32.dll stdcall';
function WinDeleteService(Service: THandle): BOOL;
  external 'DeleteService@advapi32.dll stdcall';
function WinCloseServiceHandle(Service: THandle): BOOL;
  external 'CloseServiceHandle@advapi32.dll stdcall';

{ True only once the process object is signaled: all its threads, windows and
  handles are gone and the exe is no longer locked by that process.
  OpenProcess failure is NOT success: access denied on an elevated/protected
  process means liveness could not be verified. Only "no such process" counts. }
function WaitForPidToExit(ProcessId: DWORD; TimeoutMs: DWORD): Boolean;
var
  ProcessHandle: THandle;
  WaitResult: DWORD;
  LastError: DWORD;
begin
  Result := False;
  if ProcessId = 0 then
  begin
    Result := True;
    Exit;
  end;
  ProcessHandle := WinOpenProcess(PROCESS_SYNCHRONIZE, False, ProcessId);
  if ProcessHandle = 0 then
  begin
    LastError := WinGetLastError;
    Result := LastError = ERROR_INVALID_PARAMETER; { no such process: already exited }
    Exit;
  end;
  WaitResult := WinWaitForSingleObject(ProcessHandle, TimeoutMs);
  WinCloseHandle(ProcessHandle);
  Result := WaitResult = WAIT_SIGNALED;
end;

{ Ask the running app to leave gracefully, then wait for its process to end.
  Returns False on timeout OR when the app is alive but cannot be signalled, so
  every caller aborts before touching locked files. Never signals by force. }
function AskAppToExit(TimeoutMs: DWORD): Boolean;
var
  Window: HWND;
  ProcessId: DWORD;
begin
  Window := FindWindowByClassName('{#AppWindowClass}');
  if Window = 0 then
  begin
    { No anchor window. The lifetime mutex tells "genuinely not running" apart
      from "running without a top-level window" (tray-only / window destroyed).
      The latter cannot be reached by PostMessage: refuse, do not guess. }
    Result := not CheckForMutexes('{#AppLivenessMutex}');
    Exit;
  end;
  ProcessId := 0;
  WinThreadProcessId(Window, ProcessId);
  if ProcessId = 0 then
  begin
    { Window vanished between the calls: fall back to the liveness probe. }
    Result := not CheckForMutexes('{#AppLivenessMutex}');
    Exit;
  end;
  if not WinPostMessage(Window, WM_GRACEFUL_EXIT, 0, 0) then
  begin
    Result := False; { not delivered (for example blocked by UIPI) }
    Exit;
  end;
  Result := WaitForPidToExit(ProcessId, TimeoutMs);
end;

{ Stops the bundled service through the Service Control Manager and waits until it
  reports SERVICE_STOPPED. Returns True if it was stopped or was not installed. }
function StopBundledService: Boolean;
var
  Manager, Service: THandle;
  Status: TServiceStatus;
  LastError: DWORD;
  I: Integer;
begin
  Result := False;
  Manager := WinOpenSCManager('', 'ServicesActive', SC_MANAGER_CONNECT);
  if Manager = 0 then
  begin
    Log(Format('Service stop: OpenSCManager failed (%d).', [WinGetLastError]));
    Exit;
  end;
  Service := WinOpenService(Manager, SERVICE_NAME, SERVICE_QUERY_STATUS or SERVICE_STOP);
  if Service = 0 then
  begin
    LastError := WinGetLastError;
    WinCloseServiceHandle(Manager);
    if LastError = ERROR_SERVICE_DOES_NOT_EXIST then
    begin
      Log('Service stop: wkb-service is not installed; nothing to stop.');
      Result := True;
      Exit;
    end;
    Log(Format('Service stop: OpenService failed (%d).', [LastError]));
    Exit;
  end;
  if not WinQueryServiceStatus(Service, Status) then
  begin
    Log(Format('Service stop: initial QueryServiceStatus failed (%d).', [WinGetLastError]));
    WinCloseServiceHandle(Service);
    WinCloseServiceHandle(Manager);
    Exit;
  end;
  for I := 1 to 150 do
  begin
    if Status.dwCurrentState = SERVICE_STOPPED then
      Break;
    if Status.dwCurrentState <> SERVICE_STOP_PENDING then
      WinControlService(Service, SERVICE_CONTROL_STOP, Status);
    Sleep(100);
    if not WinQueryServiceStatus(Service, Status) then
    begin
      Log(Format('Service stop: QueryServiceStatus failed (%d).', [WinGetLastError]));
      WinCloseServiceHandle(Service);
      WinCloseServiceHandle(Manager);
      Exit;
    end;
  end;
  Result := Status.dwCurrentState = SERVICE_STOPPED;
  if Result then
    Log('Service stop: wkb-service is STOPPED.')
  else
    Log(Format('Service stop: timed out, state=%d.', [Status.dwCurrentState]));
  WinCloseServiceHandle(Service);
  WinCloseServiceHandle(Manager);
end;

{ Removes the bundled service registration. Only called by uninstall after the
  service was stopped and no process from the install folder remains. }
function DeleteBundledService: Boolean;
var
  Manager, Service: THandle;
  LastError: DWORD;
begin
  Result := False;
  Manager := WinOpenSCManager('', 'ServicesActive', SC_MANAGER_CONNECT);
  if Manager = 0 then
  begin
    Log(Format('Service delete: OpenSCManager failed (%d).', [WinGetLastError]));
    Exit;
  end;
  Service := WinOpenService(Manager, SERVICE_NAME, DELETE_SERVICE);
  if Service = 0 then
  begin
    LastError := WinGetLastError;
    WinCloseServiceHandle(Manager);
    if LastError = ERROR_SERVICE_DOES_NOT_EXIST then
    begin
      Log('Service delete: wkb-service is already absent.');
      Result := True;
      Exit;
    end;
    Log(Format('Service delete: OpenService failed (%d).', [LastError]));
    Exit;
  end;
  Result := WinDeleteService(Service);
  if not Result then
    Log(Format('Service delete: DeleteService failed (%d).', [WinGetLastError]))
  else
    Log('Service delete: wkb-service marked for deletion.');
  WinCloseServiceHandle(Service);
  WinCloseServiceHandle(Manager);
end;

{ True when ImagePath is an executable living inside the install directory. }
function IsInstalledImage(const ImagePath: String): Boolean;
var
  AppDir: String;
begin
  AppDir := AddBackslash(ExpandConstant('{app}'));
  Result := Pos(Lowercase(AppDir), Lowercase(ImagePath)) = 1;
end;

{ Names of executables this product may leave running from the install folder: the tray app and
  the bundled service process. Used only when the image path cannot be inspected. }
function IsOurProcessName(const Name: String): Boolean;
begin
  Result := (Lowercase(Name) = Lowercase('{#AppExeName}')) or (Lowercase(Name) = Lowercase(BUNDLED_HELPER_EXE));
end;

{ UNINSTALL POLICY: terminate, do not ask. Enumerates every process, keeps the
  ones whose executable image is under the install directory (main exe, bundled
  helper, hidden/tray-only/hung instances alike), TerminateProcess each and wait
  until its process object is signaled. Inno's own uninstaller processes are
  skipped by name (unins*.exe). Returns False if anything could not be proven
  dead, so the caller aborts before deleting a single file. }
function TerminateInstalledProcesses: Boolean;
var
  Snapshot: DWORD;
  Entry: TProcessEntry32W;
  CurrentPid: DWORD;
  ProcessHandle: THandle;
  ImagePath: String;
  ImageSize: DWORD;
  EntryName: String;
  FileName: String;
  WaitResult: DWORD;
  LastError: DWORD;
  I: Integer;
begin
  Result := True;
  Snapshot := WinCreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
  if Snapshot = INVALID_HANDLE_VALUE then
  begin
    Log('Uninstall cleanup: CreateToolhelp32Snapshot failed.');
    Result := False;
    Exit;
  end;
  CurrentPid := WinGetCurrentProcessId;
  Entry.dwSize := SizeOf(Entry);
  if WinProcess32First(Snapshot, Entry) then
  begin
    repeat
      if (Entry.th32ProcessID <> 0) and (Entry.th32ProcessID <> CurrentPid) then
      begin
        EntryName := '';
        for I := 0 to 259 do
          if Entry.szExeFile[I] <> #0 then
            EntryName := EntryName + Entry.szExeFile[I];
        ProcessHandle := WinOpenProcess(PROCESS_TERMINATE or PROCESS_SYNCHRONIZE or PROCESS_QUERY_LIMITED_INFORMATION, False, Entry.th32ProcessID);
        if ProcessHandle <> 0 then
        begin
          ImagePath := '';
          ImageSize := MAX_EXE_PATH;
          SetLength(ImagePath, MAX_EXE_PATH);
          if WinQueryFullProcessImageName(ProcessHandle, 0, ImagePath, ImageSize) then
          begin
            SetLength(ImagePath, ImageSize);
            FileName := Lowercase(ExtractFileName(ImagePath));
            if (Copy(FileName, 1, 5) <> 'unins') and IsInstalledImage(ImagePath) then
            begin
              Log('Uninstall cleanup: terminating ' + ImagePath);
              WinTerminateProcess(ProcessHandle, 1);
              WaitResult := WinWaitForSingleObject(ProcessHandle, KILL_WAIT_MS);
              if WaitResult <> WAIT_SIGNALED then
              begin
                Log('Uninstall cleanup: process still alive after termination.');
                Result := False;
              end;
            end;
          end
          else if IsOurProcessName(EntryName) then
          begin
            { Could not read the image path. If the name is ours we cannot prove
              it is unrelated, so refuse to continue blindly. }
            Log('Uninstall cleanup: cannot query image path of ' + EntryName);
            Result := False;
          end;
          WinCloseHandle(ProcessHandle);
        end
        else if IsOurProcessName(EntryName) then
        begin
          LastError := WinGetLastError;
          if LastError <> ERROR_INVALID_PARAMETER then
          begin
            { Typically a process running at a higher integrity level than this
              elevated uninstaller. It is still alive, so do not pretend cleanup
              succeeded. ERROR_INVALID_PARAMETER means it exited between snapshot
              and open. }
            Log(Format('Uninstall cleanup: cannot open %s (%d).', [EntryName, LastError]));
            Result := False;
          end;
        end;
      end;
    until not WinProcess32Next(Snapshot, Entry);
  end;
  WinCloseHandle(Snapshot);
end;

{ Called by Setup before any file is installed. Returning a non-empty string aborts. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  LauncherPid: DWORD;
begin
  Result := '';
  NeedsRestart := False;
  { Self-upgrade path: the updater passed /WAITPID=<its own pid>, launched us,
    and is now exiting through its normal shutdown path. }
  LauncherPid := StrToIntDef(ExpandConstant('{param:WAITPID|}'), 0);
  if LauncherPid <> 0 then
  begin
    if not WaitForPidToExit(LauncherPid, SELF_UPDATE_WAIT_MS) then
    begin
      Result := CustomMessage('WaitForExitFailed');
      Exit;
    end;
  end;
  { Manual install / reinstall / upgrade: ask whichever instance is left to exit. }
  if not AskAppToExit(INTERACTIVE_EXIT_WAIT_MS) then
  begin
    Result := CustomMessage('AppMustExit');
    Exit;
  end;
  { The bundled service executable lives under wkb in the install folder and must be fully stopped
    before Inno replaces those files. Failure aborts before any file is touched. }
  if not StopBundledService then
  begin
    Result := CustomMessage('ServiceStopFailed');
    Exit;
  end;
end;

function RelaunchRequested: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;

{ After files are installed, register/repoint the bundled service from the new
  installed wkb copy and wait for the helper. A non-zero helper exit code is a real
  failure: surface it instead of reporting a successful install. }
procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
  Launched: Boolean;
begin
  if CurStep = ssPostInstall then
  begin
    Log('Service install: running installed keymapper.exe --install-service --no-result');
    Launched := Exec(ExpandConstant('{app}\{#AppExeName}'), '--install-service --no-result', ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, ResultCode);
    if not Launched then
    begin
      Log('Service install: helper could not be launched.');
      RaiseException(CustomMessage('ServiceInstallFailed'));
    end;
    if ResultCode <> 0 then
    begin
      Log(Format('Service install: helper failed with exit code %d.', [ResultCode]));
      RaiseException(CustomMessage('ServiceInstallFailed'));
    end;
    Log('Service install: wkb-service is installed and running.');
  end;
end;

{ No prompt and no early exit request: this runs before Inno asks the user to
  confirm. The forced stop happens in CurUninstallStepChanged(usUninstall),
  after confirmation and before PerformUninstall. }
function InitializeUninstall(): Boolean;
begin
  Result := True;
end;

{ Inno removes its own installed files, shortcuts and uninstall entry only if
  they are not locked. It never asks a running app to close, so stop the app
  here first. This callback runs after confirmation and before PerformUninstall.
  Service registration belongs to this product and is removed here after stop.
  User data directories are never touched here. }
procedure CurUninstallStepChanged(UninstallStep: TUninstallStep);
begin
  if UninstallStep = usUninstall then
  begin
    if not StopBundledService then
      RaiseException(CustomMessage('UninstallServiceStopFailed'));
    if not TerminateInstalledProcesses then
      RaiseException(CustomMessage('UninstallKillFailed'));
    if not DeleteBundledService then
      RaiseException(CustomMessage('UninstallServiceFailed'));
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', '{#AutostartValueName}');
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run', '{#AutostartValueName}');
  end;
end;
