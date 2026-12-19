; VEYRO (Rust engine) - Inno Setup 6. Build: powershell -ExecutionPolicy Bypass -File app-rust\build\installer.ps1
; Own AppId, folder, tasks and data folder (VEYRO-RS), so it never mixes with the old C# version (app\installer\VEYRO.iss).
; Since 2.2.0 it REPLACES that version: its own uninstaller is run after its logs were copied (see RemoveOldVeyro).
; The AppId is the one of the Rust trial: installing this version replaces the trial and 2.1.0 too.
#define AppName "VEYRO"
#ifndef AppVersion
  #define AppVersion "2.5.4"
#endif
#define Dist "..\artifacts\dist"

[Setup]
AppId={{5B0E6C1D-94A7-4E0B-9D52-2F6A7C83E1B4}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=VEYRO
AppCopyright=© 2026 Shadow
VersionInfoCopyright=© 2026 Shadow
VersionInfoVersion={#AppVersion}
VersionInfoDescription={#AppName} Kurulum
DefaultDirName={autopf}\VEYRO-RS
; The elevated tasks are only created for a copy under Program Files (engine: sys/autostart.rs), so the folder is fixed.
DisableDirPage=yes
UsePreviousAppDir=no
DefaultGroupName={#AppName}
UsePreviousGroup=no
DisableProgramGroupPage=yes
PrivilegesRequired=admin
; The WinDivert driver needs 64-bit Intel/AMD Windows.
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0
InfoBeforeFile=BILGI.txt
OutputDir=..\artifacts\installer
OutputBaseFilename=VEYRO-Kurulum-{#AppVersion}
SetupIconFile=..\ui\Assets\veyro.ico
WizardSmallImageFile=..\ui\Assets\logo.png
Compression=lzma2/ultra
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\VEYRO.exe

[Languages]
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "noprompt"; Description: "VEYRO'yu açarken her seferinde yönetici izni sorma (izin yalnızca şimdi bir kez verilir; diğer programlar etkilenmez)"; GroupDescription: "Seçenekler:"
Name: "autostart"; Description: "Windows açılınca VEYRO'yu arka planda başlat (görünmez)"; GroupDescription: "Seçenekler:"

[InstallDelete]
; Shortcuts of the trial and of 2.1.0 (same AppId, other names).
Type: files; Name: "{autodesktop}\VEYRO Rust (kurulu).lnk"
Type: files; Name: "{autodesktop}\VEYRO Rust.lnk"
Type: filesandordirs; Name: "{commonprograms}\VEYRO Rust (deneme)"
Type: filesandordirs; Name: "{commonprograms}\VEYRO Rust"

[Files]
Source: "{#Dist}\*"; DestDir: "{app}"; Excludes: "*.sys"; Flags: ignoreversion
; Windows keeps a loaded driver file in use; it is identical in every version, so an existing copy is left as it is.
Source: "{#Dist}\WinDivert64.sys"; DestDir: "{app}"; Flags: onlyifdoesntexist uninsrestartdelete
Source: "..\native\LICENSE-WinDivert.txt"; DestDir: "{app}\lisanslar"; Flags: ignoreversion
Source: "UCUNCU-TARAF-LISANSLARI.txt"; DestDir: "{app}\lisanslar"; Flags: ignoreversion
Source: "RUST-STANDART-KUTUPHANE-LISANSLARI.txt"; DestDir: "{app}\lisanslar"; Flags: ignoreversion
Source: "..\third_party\WinDivert-2.2.2-kaynak.zip"; DestDir: "{app}\lisanslar"; Flags: ignoreversion
Source: "..\third_party\WinDivert-2.2.2-kaynak.txt"; DestDir: "{app}\lisanslar"; Flags: ignoreversion
Source: "..\LISANS.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "KULLANIM.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "BILGI.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\VEYRO.exe"; WorkingDir: "{app}"; Comment: "Discord'a kesintisiz erişim"
Name: "{group}\Kullanım kılavuzu"; Filename: "{app}\KULLANIM.txt"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\VEYRO.exe"; WorkingDir: "{app}"; Comment: "Discord'a kesintisiz erişim"; Tasks: desktopicon

[Run]
Filename: "{app}\VEYRO.exe"; Description: "VEYRO'yu şimdi başlat"; Flags: postinstall nowait skipifsilent; Check: MayLaunch

[UninstallRun]
; Closes a running instance, deletes the tasks, flushes the DNS cache; removes the driver unless another program uses it.
Filename: "{app}\VEYRO.exe"; Parameters: "--cleanup"; Flags: runhidden waituntilterminated; RunOnceId: "CleanupVEYRORS"

[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\VEYRO-RS"
Type: filesandordirs; Name: "{app}\guncelleme"

[Code]
const
  Instance = 'Global\VEYRO-RS.Instance';
  // The old C# VEYRO (1.2.5 and earlier); a 32-bit installer, so it is in the 32-bit registry view.
  OldKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{8C2D5E47-1B9A-4F36-A0D8-6E3F71B4C925}_is1';
  ThisKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{5B0E6C1D-94A7-4E0B-9D52-2F6A7C83E1B4}_is1';
  // The 2.5.2.2 trial: another AppId but the same folder and tasks. Its own uninstaller would remove THIS version's files.
  TrialKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{4184D25E-52F3-4BDD-A9A5-5689332B4E72}_is1';

var
  OldAutoStart, TasksPageSeen, FilesVerified: Boolean;

// "Start VEYRO now" (last page) only when the installed files matched the build.
function MayLaunch: Boolean;
begin
  Result := FilesVerified;
end;

// SHA-256 of an installed file against the value taken from the build at compile time.
function CheckInstalled(const Name, Expected: String): Boolean;
var
  Target: String;
begin
  Result := False;
  Target := ExpandConstant('{app}\') + Name;
  try
    if FileExists(Target) then
      Result := CompareText(GetSHA256OfFile(Target), Expected) = 0;
  except
    Result := False;
  end;
  if not Result then
    Log('File verification failed: ' + Name);
end;

function OldUninstaller: String;
begin
  Result := '';
  if RegQueryStringValue(HKLM32, OldKey, 'UninstallString', Result) then
    Result := RemoveQuotes(Result);
  if (Result <> '') and not FileExists(Result) then
    Result := '';
end;

function InitializeSetup: Boolean;
var
  rc: Integer;
begin
  Result := IsDotNetInstalled(net472, 0);
  if not Result then
  begin
    SuppressibleMsgBox('VEYRO için .NET Framework 4.7.2 veya daha yenisi gerekiyor. Windows Update ile sistemi güncelleyip yeniden deneyin.', mbInformation, MB_OK, IDOK);
    exit;
  end;
  // "Start with Windows" was on in the old version? Then offer it switched on here as well.
  OldAutoStart := (OldUninstaller <> '') and
    Exec(ExpandConstant('{sys}\schtasks.exe'), '/Query /TN "VEYRO"', '', SW_HIDE, ewWaitUntilTerminated, rc) and (rc = 0);
end;

// Update: "start with Windows" was switched off inside VEYRO (no task)? Then it must not be offered switched on again.
function AutoStartSwitchedOff: Boolean;
var
  rc: Integer;
begin
  Result := (RegKeyExists(HKLM64, ThisKey) or RegKeyExists(HKLM64, TrialKey)) and
    Exec(ExpandConstant('{cmd}'), '/C schtasks /Query /FO CSV /NH | findstr /L /C:"VEYRO-RS-S-1-"', ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, rc) and (rc = 1);
end;

// Takes the 2.5.2.2 trial out of "Installed apps": only its list entry and its own uninstaller files, nothing else.
procedure ForgetTrial;
var
  u: String;
begin
  if not RegQueryStringValue(HKLM64, TrialKey, 'UninstallString', u) then
    exit;
  u := RemoveQuotes(u);
  if (CompareText(ExtractFileDir(u), ExpandConstant('{app}')) = 0) and (Pos('unins', Lowercase(ExtractFileName(u))) = 1)
    and (CompareText(u, ExpandConstant('{uninstallexe}')) <> 0) then
  begin
    DeleteFile(u);
    DeleteFile(ChangeFileExt(u, '.dat'));
    DeleteFile(ChangeFileExt(u, '.msg'));
  end;
  RegDeleteKeyIncludingSubkeys(HKLM64, TrialKey);
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpSelectTasks) and not TasksPageSeen then
    if OldAutoStart then
      WizardSelectTasks('autostart')
    else if AutoStartSwitchedOff then
      WizardSelectTasks('!autostart');
  if CurPageID = wpSelectTasks then
    TasksPageSeen := True;
end;

// The old uninstaller deletes %LOCALAPPDATA%\VEYRO: keep its logs (health*.log) first. False if any copy is not complete.
function KeepOldLogs: Boolean;
var
  f: TFindRec;
  src, dst: String;
  a, b: Integer;
begin
  Result := True;
  src := ExpandConstant('{localappdata}\VEYRO\');
  dst := ExpandConstant('{localappdata}\VEYRO-RS\');
  if not FindFirst(src + 'health*.log*', f) then
    exit;
  try
    if not ForceDirectories(dst + 'eski-kayitlar') then
    begin
      Result := False;
      exit;
    end;
    repeat
      if (f.Attributes and FILE_ATTRIBUTE_DIRECTORY) = 0 then
        if not (FileCopy(src + f.Name, dst + 'eski-kayitlar\' + f.Name, False)
          and FileSize(src + f.Name, a) and FileSize(dst + 'eski-kayitlar\' + f.Name, b) and (a = b)) then
          Result := False;
    until not FindNext(f);
  finally
    FindClose(f);
  end;
  // Tray icon choice: taken over only when this version has no settings of its own yet.
  if Result and not FileExists(dst + 'settings.json') then
    FileCopy(src + 'settings.json', dst + 'settings.json', True);
end;

// Removes the old C# VEYRO with its own uninstaller (it closes the program and deletes its tasks, shortcuts and files).
function RemoveOldVeyro: String;
var
  rc, i: Integer;
  u: String;
begin
  Result := '';
  u := OldUninstaller;
  if u = '' then
    exit;
  // Closed first, so that the last lines are in the log before it is copied.
  Exec(ExtractFilePath(u) + 'VEYRO.exe', '--exit', '', SW_HIDE, ewWaitUntilTerminated, rc);
  for i := 1 to 40 do
  begin
    if not CheckForMutexes('Global\VEYRO.Instance') then
      break;
    Sleep(250);
  end;
  if not KeepOldLogs then
  begin
    Result := 'Eski VEYRO''nun kayıtları saklanamadı, bu yüzden hiçbir şey kaldırılmadı. Kurulumu yeniden deneyin.';
    exit;
  end;
  Exec(u, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, rc);
  // The uninstaller continues from a temporary copy of itself: wait until it has really finished.
  for i := 1 to 240 do
  begin
    if not RegKeyExists(HKLM32, OldKey) and not FileExists(u) then
      exit;
    Sleep(250);
  end;
  Result := 'Eski VEYRO kaldırılamadı. Ayarlar > Uygulamalar bölümünden "VEYRO"yu kaldırıp kurulumu yeniden çalıştırın.';
end;

// Update: close a running VEYRO in its own clean way.
function CloseRunning: String; forward;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  // /DIR could name another folder: only our own folder is accepted.
  if CompareText(RemoveBackslashUnlessRoot(ExpandConstant('{app}')), ExpandConstant('{autopf}\VEYRO-RS')) <> 0 then
  begin
    Result := 'VEYRO yalnızca kendi klasörüne kurulabilir.';
    exit;
  end;
  Result := CloseRunning;
  if Result = '' then
    Result := RemoveOldVeyro;
end;

function CloseRunning: String;
var
  rc, i: Integer;
begin
  Result := '';
  if not CheckForMutexes(Instance) then
    exit;
  ExtractTemporaryFile('VEYRO.exe');
  ExtractTemporaryFile('veyro_engine.dll');
  Exec(ExpandConstant('{tmp}\VEYRO.exe'), '--exit', '', SW_HIDE, ewWaitUntilTerminated, rc);
  for i := 1 to 40 do
  begin
    if not CheckForMutexes(Instance) then
      exit;
    Sleep(250);
  end;
  Result := 'VEYRO hâlâ açık. Penceresinden "Tamamen kapat" deyip kurulumu yeniden çalıştırın.';
end;

// A task that cannot be created is reported, not hidden.
procedure Enable(const Task, Arg, What: String);
var
  rc: Integer;
begin
  if not WizardIsTaskSelected(Task) then
    exit;
  if (not Exec(ExpandConstant('{app}\VEYRO.exe'), Arg, '', SW_HIDE, ewWaitUntilTerminated, rc)) or (rc <> 0) then
    SuppressibleMsgBox(What + ' ayarı yapılamadı. VEYRO yine de kuruldu ve elle açılabilir.' + #13#10#13#10 +
      'En sık neden: bu Windows hesabı yönetici değil.', mbInformation, MB_OK, IDOK);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    // The files on disk must be the ones of this build (antivirus quarantine or a broken copy is caught here).
    // Inno cannot roll back after copying: VEYRO is then not started and no task is created; the message says why.
    FilesVerified :=
      CheckInstalled('VEYRO.exe', '{#GetSHA256OfFile(Dist + "\VEYRO.exe")}') and
      CheckInstalled('VEYRO.exe.config', '{#GetSHA256OfFile(Dist + "\VEYRO.exe.config")}') and
      CheckInstalled('veyro_engine.dll', '{#GetSHA256OfFile(Dist + "\veyro_engine.dll")}') and
      CheckInstalled('WinDivert.dll', '{#GetSHA256OfFile(Dist + "\WinDivert.dll")}') and
      CheckInstalled('WinDivert64.sys', '{#GetSHA256OfFile(Dist + "\WinDivert64.sys")}') and
      CheckInstalled('dosyalar.txt', '{#GetSHA256OfFile(Dist + "\dosyalar.txt")}');
    if not FilesVerified then
    begin
      SuppressibleMsgBox('Kurulan dosyalar doğrulanamadı. VEYRO başlatılmadı ve başlangıç ayarları yapılmadı.' + #13#10#13#10 +
        'Windows Güvenliği > Koruma geçmişi bölümüne bakın, sonra kurulumu resmî sayfadan indirip yeniden çalıştırın.', mbError, MB_OK, IDOK);
      exit;
    end;
    try
      ForgetTrial;
    except
      Log('Trial entry not removed: ' + GetExceptionMessage);
    end;
    Enable('noprompt', '--quicklaunch-on', '"Yönetici izni sorma"');
    Enable('autostart', '--autostart-on', '"Windows açılınca başlat"');
  end;
end;

// Windows may hold the folder a moment longer while the driver file is released. RemoveDir never deletes a non-empty folder.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  i: Integer;
begin
  if CurUninstallStep = usDone then
    for i := 1 to 20 do
    begin
      if (not DirExists(ExpandConstant('{app}'))) or RemoveDir(ExpandConstant('{app}')) then
        exit;
      Sleep(250);
    end;
end;
