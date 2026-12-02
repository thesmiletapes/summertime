#ifndef AppVersion
  #define AppVersion "0.3.0"
#endif

[Setup]
AppId={{8C6E4D12-5A2F-4E90-9F7B-3B1A2D4E5F60}
AppName=summertime
AppVersion={#AppVersion}
AppVerName=summertime {#AppVersion}
AppPublisher=thesmiletapes
AppPublisherURL=https://github.com/thesmiletapes/summertime
AppSupportURL=https://github.com/thesmiletapes/summertime/issues
AppUpdatesURL=https://github.com/thesmiletapes/summertime/releases
DefaultDirName={commonpf64}\thesmiletapes\summertime
DisableDirPage=yes
DisableProgramGroupPage=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\target\dist
OutputBaseFilename=summertime-{#AppVersion}-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
UsedUserAreasWarning=no
#if VER >= 0x06030000
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#else
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
#endif
UninstallDisplayName=summertime {#AppVersion}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Types]
Name: "full"; Description: "Full installation (VST3 + CLAP)"
Name: "custom"; Description: "Custom installation"; Flags: iscustom

[Components]
Name: "vst3"; Description: "VST3 plugin (C:\Program Files\Common Files\VST3)"; Types: full custom
Name: "clap"; Description: "CLAP plugin (C:\Program Files\Common Files\CLAP)"; Types: full custom

[Dirs]
; Create user presets folder without ever removing user presets on uninstall.
Name: "{userappdata}\thesmiletapes\summertime\presets"; Flags: uninsneveruninstall

[Files]
Source: "..\..\target\bundled\summertime.vst3\*"; DestDir: "{commoncf64}\VST3\summertime.vst3"; Components: vst3; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\..\target\bundled\summertime.clap"; DestDir: "{commoncf64}\CLAP"; Components: clap; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Code]
function FindRunningDaws(): String;
var
  Locator, Services, Processes: Variant;
  I: Integer;
  ProcName: String;
begin
  Result := '';
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Services := Locator.ConnectServer('.', 'root\cimv2');
    Processes := Services.ExecQuery(
      'SELECT Name FROM Win32_Process WHERE ' +
      'Name = "FL64.exe" OR Name = "FL.exe" OR ' +
      'Name LIKE "Ableton Live%.exe" OR ' +
      'Name = "reaper.exe" OR Name = "Bitwig Studio.exe"');
    for I := 0 to Processes.Count - 1 do
    begin
      ProcName := Processes.ItemIndex(I).Properties_.Item('Name').Value;
      if Pos(ProcName, Result) = 0 then
      begin
        if Result <> '' then
          Result := Result + ', ';
        Result := Result + ProcName;
      end;
    end;
  except
    Result := '';
  end;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = wpSelectComponents then
  begin
    if not WizardIsComponentSelected('vst3') and not WizardIsComponentSelected('clap') then
    begin
      SuppressibleMsgBox('Select at least one plugin format (VST3 or CLAP).', mbError, MB_OK, IDOK);
      Result := False;
    end;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  RunningDaws: String;
  Msg: String;
begin
  Result := '';
  if WizardSilent() then
    Exit;
  RunningDaws := FindRunningDaws();
  while RunningDaws <> '' do
  begin
    Msg := 'Please close the following DAW application(s) before installing summertime:' +
      Chr(13) + Chr(10) + Chr(13) + Chr(10) + RunningDaws + Chr(13) + Chr(10) + Chr(13) + Chr(10) +
      'Click Retry after closing them, or Cancel to abort installation.';
    if SuppressibleMsgBox(Msg, mbError, MB_RETRYCANCEL, IDCANCEL) = IDCANCEL then
    begin
      Result := 'Installation aborted because a DAW is still running (' + RunningDaws + ').';
      Exit;
    end;
    RunningDaws := FindRunningDaws();
  end;
end;

function InitializeUninstall(): Boolean;
var
  RunningDaws: String;
  Msg: String;
begin
  Result := True;
  if UninstallSilent() then
    Exit;
  RunningDaws := FindRunningDaws();
  while RunningDaws <> '' do
  begin
    Msg := 'Please close the following DAW application(s) before uninstalling summertime:' +
      Chr(13) + Chr(10) + Chr(13) + Chr(10) + RunningDaws + Chr(13) + Chr(10) + Chr(13) + Chr(10) +
      'Click Retry after closing them, or Cancel to abort uninstallation.';
    if SuppressibleMsgBox(Msg, mbError, MB_RETRYCANCEL, IDCANCEL) = IDCANCEL then
    begin
      Result := False;
      Exit;
    end;
    RunningDaws := FindRunningDaws();
  end;
end;
