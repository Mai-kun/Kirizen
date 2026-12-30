; Inno Setup 7.1.1. The packaging driver supplies Stage, ReleaseVersion,
; output directory and output name. Never include a portable marker here.
#define Identity "CD913B3C-90FD-410E-B9A0-E2AB6366FC7B"
#define Menu "{autoprograms}\Kirizen"
#define Desktop "{autodesktop}\Kirizen"
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
AppId={{{#Identity}}
AppName=Kirizen
AppVersion={#ReleaseVersion}
AppPublisher=Mai-kun
VersionInfoVersion={#ReleaseVersion}.0
VersionInfoDescription=Kirizen Setup
SetupIconFile=kirizen.ico
SetupArchitecture=x64
ArchitecturesAllowed=x64os
MinVersion=10.0.22000
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UsePreviousPrivileges=yes
DefaultDirName={autopf}\Kirizen
UsePreviousAppDir=yes
DisableDirPage=auto
DisableProgramGroupPage=yes
UsePreviousTasks=yes
; The helper updates exactly the installed set. Preserve the existing
; uninstaller, its data file, registration, link digests and task choices.
Uninstallable=not HelperUpgrade
CreateUninstallRegKey=not HelperUpgrade
UninstallDisplayIcon={app}\kirizen.exe
SetupMutex=Global\Kirizen-Setup-{#Identity}
CloseApplications=no
RestartApplications=no
AllowUNCPath=no
WizardStyle=modern dynamic
Compression=lzma2
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[CustomMessages]
en.Home=Start a capture with Kirizen
en.Repair=Setup could not complete the upgrade. Close Kirizen, check permissions and free space, and run this same Setup again. Keep the installation folder intact.
ru.Repair=Не удалось завершить обновление. Закройте Kirizen, проверьте права и свободное место и снова запустите этот установщик. Сохраните содержимое папки программы.
en.Space=Not enough disk space to stage the complete upgrade. Free space and retry.
ru.Space=Недостаточно места для подготовки обновления. Освободите место и повторите попытку.
en.Locked=Setup cannot replace %1. Close programs using this file, check folder permissions and try again.
ru.Locked=Не удалось заменить %1. Закройте программы, использующие файл, проверьте права на папку и повторите попытку.
ru.Home=Начать захват в Kirizen
en.DesktopLink=Create a Kirizen desktop shortcut
ru.DesktopLink=Создать ярлык Kirizen на рабочем столе
en.StartAtSignIn=Start the Kirizen hotkey listener when I sign in
ru.StartAtSignIn=Запускать обработчик горячих клавиш Kirizen при входе в систему
en.WindowsOnly=Kirizen requires Windows 11 x64.
ru.WindowsOnly=Для работы Kirizen требуется Windows 11 x64.
en.Busy=Finish recording, save your work and close all copies of Kirizen. Press Ctrl+Alt+F9 to quit the hotkey listener. Then try again.
ru.Busy=Завершите запись, сохраните работу и закройте все копии Kirizen. Нажмите Ctrl+Alt+F9 для выхода из обработчика горячих клавиш. Затем повторите попытку.
en.QueryFailed=Cannot check for running copies of Kirizen. Check Windows Management Instrumentation (WMI) and try again.
ru.QueryFailed=Не удалось проверить, запущена ли программа Kirizen. Проверьте службу инструментария управления Windows (WMI) и повторите попытку.
en.OtherInstall=An MSI or a copy installed for a different set of users was found. Back up your data and uninstall that copy before switching installers or users.
ru.OtherInstall=Обнаружена версия MSI или копия с другой областью установки. Перед сменой установщика или области установки создайте резервную копию данных и удалите предыдущую версию.
en.BadPath=Choose an empty local folder without links. For all users, use the default Program Files folder. Keep portable copies separate.
ru.BadPath=Выберите пустую локальную папку без ссылок. Для всех пользователей используйте предложенную папку в Program Files. Храните переносные копии отдельно.
en.BadVersion=Cannot replace a newer or unrecognized installation. Check the installed version and use its original folder.
ru.BadVersion=Нельзя заменить более новую или неизвестную версию. Проверьте установленную версию и используйте исходную папку.
en.PendingUpdate=An update may still be pending. Close Setup and open Kirizen Settings to finish recovery before trying again. Keep the installation folder intact.
ru.PendingUpdate=Возможно, обновление ещё не завершено. Закройте установщик и откройте настройки Kirizen для восстановления. Затем повторите установку. Сохраните содержимое папки программы.
en.LinkConflict=Kirizen cannot safely replace an existing shortcut. Move the conflicting shortcut and try again.
ru.LinkConflict=Невозможно безопасно заменить существующий ярлык. Переместите конфликтующий ярлык и повторите попытку.
en.StartConflict=The Kirizen startup entry is already in use or the path is too long. Review startup in Settings or choose a shorter path.
ru.StartConflict=Запись автозапуска Kirizen уже занята или путь слишком длинный. Проверьте автозапуск в настройках или выберите более короткий путь.
en.RemovePreferences=Also delete this user's settings.ini and recorder.ini from %1? Other Kirizen installations may use these preferences. History, screenshots and recordings will be kept.
ru.RemovePreferences=Удалить также файлы settings.ini и recorder.ini текущего пользователя из папки %1? Другие копии Kirizen могут использовать эти настройки. История, снимки и записи экрана сохранятся.
en.Kept=Some items could not be safely removed. Check your shortcuts, sign-in settings and preferences.
ru.Kept=Некоторые элементы нельзя безопасно удалить. Проверьте ярлыки, параметры автозапуска и настройки.

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopLink}"; Flags: unchecked
Name: "startup"; Description: "{cm:StartAtSignIn}"; Flags: unchecked; Check: OfferStartup

[Files]
; Stable lease for installed processes. Never replace the inode during an upgrade.
Source: "{#Stage}\LICENSE"; DestDir: "{app}"; DestName: "kirizen.installed"; Flags: onlyifdoesntexist
; Package entries are also the source of the helper's temporary extraction.
; The original install owns the uninstall records for all four executables.
Source: "{#Stage}\kirizen.exe"; DestDir: "{app}"; Flags: ignoreversion; Check: UseInnoFiles
Source: "{#Stage}\kirizen-settings.exe"; DestDir: "{app}"; Flags: ignoreversion; Check: UseInnoFiles
Source: "{#Stage}\kirizen-listener.exe"; DestDir: "{app}"; Flags: ignoreversion; Check: UseInnoFiles
Source: "{#Stage}\kirizen-recorder.exe"; DestDir: "{app}"; Flags: ignoreversion; Check: UseInnoFiles
Source: "{#Stage}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion; Check: UseInnoFiles
Source: "{#Stage}\THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion; Check: UseInnoFiles
Source: "{#Stage}\USAGE.md"; DestDir: "{app}"; Flags: ignoreversion; Check: UseInnoFiles

[Icons]
; Only remove shortcuts whose bytes still match those created by Setup.
; A single shell identity for Start, Search and the optional desktop link.
Name: "{#Menu}\Kirizen"; Filename: "{app}\kirizen.exe"; AppUserModelID: "Mai-kun.Kirizen.Capture"; IconFilename: "{app}\kirizen.exe"; Comment: "{cm:Home}"; Flags: uninsneveruninstall; Check: not HelperUpgrade
Name: "{#Desktop}"; Filename: "{app}\kirizen.exe"; AppUserModelID: "Mai-kun.Kirizen.Capture"; IconFilename: "{app}\kirizen.exe"; Comment: "{cm:Home}"; Flags: uninsneveruninstall; Tasks: desktopicon; Check: not HelperUpgrade

[Registry]
; Never log a blanket uninstall deletion. Settings can independently change
; this value after installation, including switching to another copy.
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "Kirizen"; ValueData: """{app}\kirizen-listener.exe"""; Flags: createvalueifdoesntexist; Tasks: startup; Check: OfferStartup

[Run]
Filename: "{app}\kirizen.exe"; Description: "{cm:Home}"; Flags: postinstall unchecked nowait skipifsilent runasoriginaluser; Check: not HelperUpgrade

[Code]
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{{#Identity}}_is1';
  OldMsiFamily = '{8A638FAA-BA72-490B-BD21-2ED9095FA0C8}';
  { Registry digest indices 0 through 3 belong to the legacy shortcuts. }
  LegacyDesktopIndex = 3;
  HomeIndex = 4;
  DesktopIndex = 5;
  DirectoryFlag = $10;
  ReparseFlag = $400;

type
  TLinkStatus = (LinkUnknown, LinkUnowned, LinkOwned);

var
  ManualUpgrade: Boolean;
  Payload: array[0..6] of String;
  PreviousLink: array[0..DesktopIndex] of String;

function FileAttributes(Path: String): Integer;
  external 'GetFileAttributesW@kernel32.dll stdcall';
procedure NotifyShell(Event: Integer; Flags: Cardinal; Path: String; Unused: NativeUInt);
  external 'SHChangeNotify@shell32.dll stdcall';
function DriveType(Root: String): Cardinal;
  external 'GetDriveTypeW@kernel32.dll stdcall';
function MovePayload(Source, Dest: String; Flags: Cardinal): Boolean;
  external 'MoveFileExW@kernel32.dll stdcall';
function ProbeFile(Path: String; Access, Share: Cardinal; Security: NativeUInt;
  Disposition, Flags: Cardinal; Template: NativeUInt): NativeInt;
  external 'CreateFileW@kernel32.dll stdcall';
function CloseProbe(Handle: NativeInt): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

{ Inno can replace the first executable before encountering a sharing
  violation on the second. Check all existing manual destinations before
  committing any file. OPEN_EXISTING never creates or truncates a file.
  Handles must close before Inno writes, so a later race still needs repair. }
function CheckReplacement(Name: String): String;
var
  Handle: NativeInt;
  Error: Integer;
begin
  Result := '';
  Handle := ProbeFile(AddBackslash(WizardDirValue) + Name, $40010000, 7,
    0, 3, $00200000, 0);
  if Handle = -1 then begin
    Error := DLLGetLastError;
    if (Error = 2) or (Error = 3) then Exit;
  end else if CloseProbe(Handle) then Exit;
  Result := FmtMessage(CustomMessage('Locked'), [Name]);
end;

function HelperUpgrade: Boolean;
begin
  Result := ExpandConstant('{param:KIRIZENUPGRADE|0}') = '1';
end;

function PendingUpgrade(Path: String): Boolean;
begin
  Path := AddBackslash(Path);
  Result := ((FileAttributes(Path + 'kirizen.installed') and (DirectoryFlag or ReparseFlag)) = 0)
    and ((FileAttributes(Path + '.kirizen-pending-v1') and (DirectoryFlag or ReparseFlag)) = 0);
end;

{ A direct install could make the pending version too old to replay.
  Only a missing file or directory establishes absence. Leave even a
  damaged journal untouched for recovery by the installed application. }
function JournalAbsent(Path: String): Boolean;
var
  Error: Integer;
begin
  Result := False;
  if FileAttributes(AddBackslash(Path) + '.kirizen-pending-v1') <> -1 then Exit;
  Error := DLLGetLastError;
  Result := (Error = 2) or (Error = 3);
end;

function UseInnoFiles: Boolean;
begin
  Result := not ManualUpgrade and not HelperUpgrade;
end;

{ The signed updater owns regular journals. A manual transaction uses a
  directory with a distinct version witness. Both released generations
  refuse to start while pending exists. No bytes from a journal, previous
  install or abandoned stage are trusted as replacement input. }
function ManualStage(Path: String): String;
begin
  { Do not consume a torn copy from an earlier preparation. }
  Result := AddBackslash(Path) + '.kirizen-stage-{#ReleaseVersion}-' +
    Copy(GetSHA256OfString(UTF8Encode(ExpandConstant('{tmp}'))), 1, 32);
end;

function Guard(Path: String): String;
begin
  Result := AddBackslash(Path) + '.kirizen-pending-v1';
end;

function Witness(Path: String): String;
begin
  Result := AddBackslash(Path) + 'manual-{#ReleaseVersion}';
end;

function OwnedStage(Path: String): Boolean;
var
  Entry: TFindRec;
  I: Integer;
  Known: Boolean;
begin
  Result := False;
  if ((FileAttributes(Path) and (DirectoryFlag or ReparseFlag)) <> DirectoryFlag) or
     ((FileAttributes(Witness(Path)) and (DirectoryFlag or ReparseFlag)) <> DirectoryFlag) or
     not FindFirst(AddBackslash(Path) + '*', Entry) then Exit;
  try
    repeat
      if (Entry.Name = '.') or (Entry.Name = '..') then Continue;
      if (Entry.Attributes and ReparseFlag) <> 0 then Exit;
      if (Entry.Attributes and DirectoryFlag) <> 0 then begin
        if Entry.Name <> 'manual-{#ReleaseVersion}' then Exit;
      end else begin
        Known := False;
        for I := 0 to 6 do
          if Entry.Name = Payload[I] then Known := True;
        if not Known then Exit;
      end;
    until not FindNext(Entry);
  finally
    FindClose(Entry);
  end;
  Result := True;
end;

function InitializeSetup: Boolean;
var
  Version: TWindowsVersion;
begin
  Payload[0] := 'kirizen.exe';
  Payload[1] := 'kirizen-settings.exe';
  Payload[2] := 'kirizen-listener.exe';
  Payload[3] := 'kirizen-recorder.exe';
  Payload[4] := 'LICENSE';
  Payload[5] := 'THIRD_PARTY_NOTICES.txt';
  Payload[6] := 'USAGE.md';
  GetWindowsVersionEx(Version);
  Result := Version.ProductType = VER_NT_WORKSTATION;
  if not Result then
    SuppressibleMsgBox(CustomMessage('WindowsOnly'), mbError, MB_OK, IDOK);
end;

function OfferStartup: Boolean;
begin
  { An elevated install could be running under a different account.
    Never replay an old task after the user changes startup in Settings. }
  Result := not IsAdminInstallMode and not RegKeyExists(HKA, UninstallKey);
end;

function CheckProcesses: String;
var
  Locator, Service, Matches: Variant;
begin
  Result := '';
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\CIMV2');
    Matches := Service.ExecQuery(
      'SELECT Name FROM Win32_Process WHERE Name="kirizen.exe" OR ' +
      'Name="kirizen-settings.exe" OR Name="kirizen-listener.exe" OR ' +
      'Name="kirizen-recorder.exe"');
    if Matches.Count <> 0 then Result := CustomMessage('Busy');
  except
    Result := CustomMessage('QueryFailed');
  end;
end;

{ Inspect from the drive down, before traversing each directory. Accept a
  missing tail for new installations. Require a trusted local parent. }
function SafeFolder(Path: String): Boolean;
var
  I, Attr, Error: Integer;
begin
  Result := False;
  if (Length(Path) <= 3) or (Copy(Path, 2, 2) <> ':\') or
     (DriveType(Copy(Path, 1, 3)) <> 3) then Exit;
  for I := 4 to Length(Path) + 1 do begin
    if (I <= Length(Path)) and (Path[I] <> '\') then Continue;
    Attr := FileAttributes(Copy(Path, 1, I - 1));
    if Attr = -1 then begin
      Error := DLLGetLastError;
      Result := (Error = 2) or (Error = 3);
      Exit;
    end;
    if (Attr and (ReparseFlag or DirectoryFlag)) <> DirectoryFlag then Exit;
  end;
  Result := True;
end;

function SafeDestination(Path: String; Existing: Boolean): Boolean;
var
  Entry: TFindRec;
begin
  Result := False;
  if IsAdminInstallMode and not PathSame(Path, ExpandConstant('{commonpf64}\Kirizen')) then Exit;
  if not SafeFolder(Path) then Exit;
  if not DirExists(Path) then begin
    Result := not Existing;
    Exit;
  end;
  if not FindFirst(AddBackslash(Path) + '*', Entry) then Exit;
  try
    repeat
      if (Entry.Name <> '.') and (Entry.Name <> '..') then begin
        if not Existing or SameText(Entry.Name, 'kirizen.portable') or
           ((Entry.Attributes and ReparseFlag) <> 0) then Exit;
      end;
    until not FindNext(Entry);
  finally
    FindClose(Entry);
  end;
  Result := True;
end;

function CanUpgrade(Path: String): Boolean;
var
  PreviousPath, PreviousVersion: String;
  Installed, Incoming: Int64;
begin
  Result := RegQueryStringValue(HKA, UninstallKey, 'Inno Setup: App Path', PreviousPath) and
    PathSame(Path, PreviousPath) and
    FileExists(AddBackslash(Path) + 'unins000.exe') and
    FileExists(AddBackslash(Path) + 'unins000.dat') and
    RegQueryStringValue(HKA, UninstallKey, 'DisplayVersion', PreviousVersion) and
    StrToVersion(PreviousVersion, Installed) and StrToVersion('{#ReleaseVersion}', Incoming) and
    (ComparePackedVersion(Installed, Incoming) <= 0);
end;

function LinkPath(Index: Integer): String;
begin
  case Index of
    0: Result := ExpandConstant('{#Menu}\Kirizen Capture.lnk');
    1: Result := ExpandConstant('{#Menu}\Kirizen Settings.lnk');
    2: Result := ExpandConstant('{#Menu}\Kirizen Recorder.lnk');
    LegacyDesktopIndex: Result := ExpandConstant('{autodesktop}\Kirizen Capture.lnk');
    HomeIndex: Result := ExpandConstant('{#Menu}\Kirizen.lnk');
    DesktopIndex: Result := ExpandConstant('{#Desktop}.lnk');
  end;
end;

function LinkKey(Index: Integer): String;
begin
  Result := 'KirizenLink' + IntToStr(Index);
end;

{ Do not discard ownership on a transient read failure. Explorer may still
  have a link open just after installation or activation. }
function LinkStatus(Index: Integer): TLinkStatus;
var
  Digest, Path: String;
  Attr, Error: Integer;
begin
  Path := LinkPath(Index);
  Result := LinkUnowned;
  if not RegValueExists(HKA, UninstallKey, LinkKey(Index)) then Exit;
  Result := LinkUnknown;
  if not RegQueryStringValue(HKA, UninstallKey, LinkKey(Index), Digest) or
     not SafeFolder(ExtractFileDir(Path)) then Exit;
  Attr := FileAttributes(Path);
  if Attr = -1 then begin
    Error := DLLGetLastError;
    if (Error = 2) or (Error = 3) then Result := LinkUnowned;
    Exit;
  end;
  if (Attr and (DirectoryFlag or ReparseFlag)) <> 0 then begin
    Result := LinkUnowned;
    Exit;
  end;
  try
    if GetSHA256OfFile(Path) = Digest then Result := LinkOwned
    else Result := LinkUnowned;
  except
    Log('Could not establish shortcut ownership.');
  end;
end;

function ValidateInstall: String;
var
  Path, Link, Listener: String;
  I, Error: Integer;
  Existing: Boolean;
begin
  Result := CustomMessage('OtherInstall');
  if RegValueExists(HKCU, 'Software\Kirizen\Installer', 'Installed') or
     IsMsiProductInstalled(OldMsiFamily, 0) or
     (IsAdminInstallMode and RegKeyExists(HKCU, UninstallKey)) or
     (not IsAdminInstallMode and RegKeyExists(HKLM, UninstallKey)) then Exit;

  Path := WizardDirValue;
  Existing := RegKeyExists(HKA, UninstallKey);
  if HelperUpgrade and
     (not Existing or IsAdminInstallMode) then begin
    Result := CustomMessage('BadVersion');
    Exit;
  end;
  Result := CustomMessage('BadPath');
  if not SafeDestination(Path, Existing) then Exit;
  Result := CustomMessage('BadVersion');
  if Existing and not CanUpgrade(Path) then Exit;
  if HelperUpgrade then begin
    { The helper verifies the signed intent. Setup only checks the route.
      No shell changes during recovery, even for user-edited links. }
    if PendingUpgrade(Path) then Result := CheckProcesses;
    Exit;
  end;

  Result := CustomMessage('PendingUpdate');
  if not JournalAbsent(Path) and not (Existing and OwnedStage(Guard(Path))) then Exit;
  Result := CustomMessage('LinkConflict');
  for I := HomeIndex to DesktopIndex do begin
    if (I = DesktopIndex) and not WizardIsTaskSelected('desktopicon') then Continue;
    Link := LinkPath(I);
    if not SafeFolder(ExtractFileDir(Link)) then Exit;
    if FileAttributes(Link) = -1 then begin
      Error := DLLGetLastError;
      if (Error <> 2) and (Error <> 3) then Exit;
    end else if LinkStatus(I) <> LinkOwned then Exit;
  end;

  Result := CustomMessage('StartConflict');
  if OfferStartup then begin
    Listener := AddBackslash(Path) + 'kirizen-listener.exe';
    { Any pre-existing command could reactivate a stale sign-in target. }
    if RegValueExists(HKCU, '{#RunKey}', 'Kirizen') then Exit;
    if WizardIsTaskSelected('startup') and (Length(Listener) > 257) then Exit;
  end;
  Result := CheckProcesses;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  I: Integer;
  Previous: String;
begin
  Result := ValidateInstall;
  if Result <> '' then begin
    Log(Result);
    Exit;
  end;
  if HelperUpgrade then Exit;
  ManualUpgrade := False;
  if RegKeyExists(HKA, UninstallKey) then begin
    { Only the published pre-lease distribution needs the original Inno
      migration. Never infer that route from a missing or damaged marker. }
    ManualUpgrade := not (RegQueryStringValue(HKA, UninstallKey, 'DisplayVersion', Previous)
      and (Previous = '0.1.1') and JournalAbsent(WizardDirValue));
    for I := 0 to 6 do begin
      Result := CheckReplacement(Payload[I]);
      if Result <> '' then Break;
    end;
    if Result <> '' then begin
      Log(Result);
      Exit;
    end;
  end;
  { Inno recreates the uninstall key before ssPostInstall. Capture its
    ownership records now, never the current (possibly user-edited) files. }
  for I := 0 to DesktopIndex do begin
    PreviousLink[I] := '';
    if RegValueExists(HKA, UninstallKey, LinkKey(I)) then
      if not RegQueryStringValue(HKA, UninstallKey, LinkKey(I), PreviousLink[I]) then begin
        Result := CustomMessage('LinkConflict');
        Exit;
      end;
  end;
end;

{ The shell may still have the newly created link open. Do not retry
  against a changed link or lose the user's replacement. }
function RemoveOwnLink(Index: Integer): Boolean;
var
  Attempt, Error: Integer;
begin
  Result := False;
  for Attempt := 1 to 30 do begin
    case LinkStatus(Index) of
      LinkUnowned: begin
        Result := True;
        Exit;
      end;
      LinkUnknown: begin
        Sleep(100);
        Continue;
      end;
    end;
    if DeleteFile(LinkPath(Index)) then begin
      { SHCNE_DELETE with SHCNF_PATHW for this one removed shell item. }
      NotifyShell($4, $5, LinkPath(Index), 0);
      Result := True;
      Exit;
    end;
    Error := DLLGetLastError;
    Log(Format('Shortcut %d removal error %d', [Index, Error]));
    if (Error <> 5) and (Error <> 32) and (Error <> 33) then Exit;
    Sleep(100);
  end;
end;

{ Inno's ordinary CopyFiles can delete the old executable before moving
  its replacement. During a journalled update every launcher must remain
  runnable at every interruption point. Only this authenticated Setup is
  the source of bytes. Never reuse a previous stage, even after a crash. }
procedure ReplaceProgram(Name: String);
var
  Source, Stage, Target, Digest: String;
  Attempt, Error: Integer;
begin
  ExtractTemporaryFile(Name);
  Source := ExpandConstant('{tmp}\') + Name;
  Digest := GetSHA256OfFile(Source);
  Target := AddBackslash(WizardDirValue) + Name;
  Stage := AddBackslash(WizardDirValue) + '.kirizen-stage-' +
    Copy(GetSHA256OfString(UTF8Encode(ExpandConstant('{tmp}'))), 1, 32) + '.tmp';
  if not CopyFile(Source, Stage, True) then RaiseException(CustomMessage('BadPath'));
  try
    for Attempt := 1 to 150 do begin
      if ((FileAttributes(Stage) and (DirectoryFlag or ReparseFlag)) <> 0) or
         (GetSHA256OfFile(Stage) <> Digest) then RaiseException(CustomMessage('BadPath'));
      { Same directory, REPLACE_EXISTING and WRITE_THROUGH. No copy fallback. }
      if MovePayload(Stage, Target, 9) then begin
        Stage := '';
        Exit;
      end;
      Error := DLLGetLastError;
      if (Error <> 5) and (Error <> 32) and (Error <> 33) then
        RaiseException(SysErrorMessage(Error));
      if Attempt = 1 then Log('Kirizen pending executable replacement: ' + Name);
      Sleep(100);
    end;
    RaiseException(CustomMessage('Busy'));
  finally
    if Stage <> '' then
      if ((FileAttributes(Stage) and (DirectoryFlag or ReparseFlag)) = 0) and
         (GetSHA256OfFile(Stage) = Digest) then DeleteFile(Stage);
  end;
end;

{ Stage on the destination volume before modifying any installed file.
  On retry, each missing staged file must already match this exact Setup.
  Existing uninstall records continue to own the seven installed paths. }
procedure CommitManual;
var
  Root, Stage, Pending, Source, FromPath, Target: String;
  Digest: array[0..6] of String;
  I, Attempt: Integer;
  Free, Total, Required, Size: Int64;
  Lease: NativeInt;
  Recovering: Boolean;
begin
  Root := AddBackslash(WizardDirValue);
  Pending := Guard(Root);
  Recovering := not JournalAbsent(Root);
  Stage := ManualStage(Root);
  if Recovering then begin
    if not OwnedStage(Pending) or (FileAttributes(Stage) <> -1) then
      RaiseException(CustomMessage('PendingUpdate'));
    Stage := Pending;
  end;
  Required := 0;
  for I := 0 to 6 do begin
    ExtractTemporaryFile(Payload[I]);
    Source := ExpandConstant('{tmp}\') + Payload[I];
    Digest[I] := GetSHA256OfFile(Source);
    if not FileSize64(Source, Size) then RaiseException(CustomMessage('Repair'));
    Required := Required + Size;
  end;
  if not Recovering then begin
    if not GetSpaceOnDisk64(Root, Free, Total) or (Free < Required) then
      RaiseException(CustomMessage('Space'));
    if not CreateDir(Stage) or not CreateDir(Witness(Stage)) then
      RaiseException(CustomMessage('Repair'));
  end;
  for I := 0 to 6 do begin
    FromPath := AddBackslash(Stage) + Payload[I];
    if not FileExists(FromPath) then begin
      if Recovering then FromPath := Root + Payload[I]
      else if not CopyFile(ExpandConstant('{tmp}\') + Payload[I], FromPath, True) then
        RaiseException(CustomMessage('Repair'));
    end;
    if ((FileAttributes(FromPath) and (DirectoryFlag or ReparseFlag)) <> 0) or
       (GetSHA256OfFile(FromPath) <> Digest[I]) then RaiseException(CustomMessage('Repair'));
  end;
  { Existing readers prevent this exclusive open. New launches cannot
    acquire their shared lease between process preflight and publication. }
  Lease := ProbeFile(Root + 'kirizen.installed', $80000000, 0, 0, 3, $00200000, 0);
  if Lease = -1 then RaiseException(CustomMessage('Busy'));
  try
    if not Recovering and not MovePayload(Stage, Pending, 8) then
      RaiseException(CustomMessage('Repair'));
    for I := 0 to 6 do begin
      FromPath := AddBackslash(Pending) + Payload[I];
      Target := Root + Payload[I];
      if FileExists(FromPath) then begin
        for Attempt := 1 to 100 do begin
          if MovePayload(FromPath, Target, 9) then Break;
          if Attempt = 100 then RaiseException(CustomMessage('Repair'));
          Sleep(100);
        end;
      end;
      if GetSHA256OfFile(Target) <> Digest[I] then RaiseException(CustomMessage('Repair'));
    end;
  finally
    CloseProbe(Lease);
  end;
end;

{ Keep the durable guard until Inno has recorded registration and the
  new shortcut proofs. A busy directory can delay the final rename. }
procedure FinishManual;
var
  Stage, Pending: String;
  Attempt: Integer;
begin
  Stage := ManualStage(WizardDirValue);
  Pending := Guard(WizardDirValue);
  if not OwnedStage(Pending) then RaiseException(CustomMessage('Repair'));
  for Attempt := 1 to 100 do begin
    if MovePayload(Pending, Stage, 8) then begin
      if not RemoveDir(Witness(Stage)) or not RemoveDir(Stage) then
        Log('Retained manual Setup staging directory.');
      Exit;
    end;
    if Attempt = 1 then Log('Kirizen manual retirement pending');
    Sleep(100);
  end;
  RaiseException(CustomMessage('Repair'));
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  I: Integer;
begin
  if HelperUpgrade then begin
    if CurStep = ssInstall then begin
      if IsAdminInstallMode or not CanUpgrade(WizardDirValue) or
         not SafeDestination(WizardDirValue, True) or
         not PendingUpgrade(WizardDirValue) then RaiseException(CustomMessage('BadVersion'));
      ReplaceProgram('kirizen.exe');
      ReplaceProgram('kirizen-settings.exe');
      ReplaceProgram('kirizen-listener.exe');
      ReplaceProgram('kirizen-recorder.exe');
      ReplaceProgram('LICENSE');
      ReplaceProgram('THIRD_PARTY_NOTICES.txt');
      ReplaceProgram('USAGE.md');
    end;
    if CurStep = ssPostInstall then begin
      if not CanUpgrade(WizardDirValue) or
         not RegWriteStringValue(HKCU, UninstallKey, 'DisplayVersion', '{#ReleaseVersion}') then
        RaiseException(CustomMessage('BadVersion'));
    end;
    Exit;
  end;
  if CurStep = ssInstall then begin
    if ManualUpgrade then CommitManual
    else if not JournalAbsent(WizardDirValue) then RaiseException(CustomMessage('PendingUpdate'));
  end;
  if CurStep <> ssPostInstall then Exit;
  { Record both new links before retiring any of the legacy shortcuts. }
  for I := HomeIndex to DesktopIndex do begin
    if (I = DesktopIndex) and not WizardIsTaskSelected('desktopicon') then Continue;
    if not RegWriteStringValue(HKA, UninstallKey, LinkKey(I),
      GetSHA256OfFile(LinkPath(I))) then
      RaiseException(CustomMessage('LinkConflict'));
  end;
  for I := 0 to DesktopIndex do begin
    if (I = HomeIndex) or
       ((I = DesktopIndex) and WizardIsTaskSelected('desktopicon')) then Continue;
    { Reconstitute only our old proof, then compare the on-disk bytes at
      deletion time. This also covers a newly deselected desktop task. }
    if PreviousLink[I] <> '' then
      if not RegWriteStringValue(HKA, UninstallKey, LinkKey(I), PreviousLink[I]) then
        RaiseException(CustomMessage('LinkConflict'));
    { Leave user replacements and links without a digest alone. Retain the
      digest on a sharing violation so a future repair can retry safely. }
    if not RemoveOwnLink(I) then
      SuppressibleMsgBox(CustomMessage('Kept'), mbInformation, MB_OK, IDOK)
    else RegDeleteValue(HKA, UninstallKey, LinkKey(I));
  end;
  if ManualUpgrade then FinishManual;
end;

{ Match src/startup.rs, including the REG_SZ type, exact UTF-16 bytes and
  single terminator. RegQueryStringValue also accepts expandable strings. }
function OpenUser(Access: Cardinal; var Key: NativeUInt): Integer;
  external 'RegOpenCurrentUser@advapi32.dll stdcall';
function OpenKey(Key: NativeUInt; SubKey: String; Options, Access: Cardinal;
  var Opened: NativeUInt): Integer;
  external 'RegOpenKeyExW@advapi32.dll stdcall';
function QueryValue(Key: NativeUInt; Name: String; Reserved: NativeUInt;
  var Kind: Cardinal; Data: String; var Bytes: Cardinal): Integer;
  external 'RegQueryValueExW@advapi32.dll stdcall';
function DeleteValue(Key: NativeUInt; Name: String): Integer;
  external 'RegDeleteValueW@advapi32.dll stdcall';
function CloseKey(Key: NativeUInt): Integer;
  external 'RegCloseKey@advapi32.dll stdcall';

function RemoveStartup: Boolean;
var
  User, Key: NativeUInt;
  Kind, Bytes: Cardinal;
  Data, Expected: String;
begin
  Result := True;
  if not RegValueExists(HKCU, '{#RunKey}', 'Kirizen') then Exit;
  Result := False;
  if OpenUser($20019, User) <> 0 then Exit;
  try
    if OpenKey(User, '{#RunKey}', 0, 3, Key) <> 0 then Exit;
    try
      Data := StringOfChar('?', 260);
      Bytes := 520;
      Expected := ExpandConstant('"{app}\kirizen-listener.exe"') + #0;
      if QueryValue(Key, 'Kirizen', 0, Kind, Data, Bytes) <> 0 then Exit;
      if (Kind <> 1) or (Bytes <> 2 * Length(Expected)) or
         (Copy(Data, 1, Length(Expected)) <> Expected) then begin
        Result := True;
        Exit;
      end;
      Result := DeleteValue(Key, 'Kirizen') = 0;
    finally
      CloseKey(Key);
    end;
  finally
    CloseKey(User);
  end;
end;

function RemovePreference(Path: String; Limit: Integer; Second, Third: String): Boolean;
var
  Attr, Error, Size: Integer;
  Lines: TArrayOfString;
begin
  Result := False;
  if not SafeFolder(ExtractFileDir(Path)) then Exit;
  Attr := FileAttributes(Path);
  if Attr = -1 then begin
    Error := DLLGetLastError;
    Result := (Error = 2) or (Error = 3);
    Exit;
  end;
  if (Attr and (DirectoryFlag or ReparseFlag)) <> 0 then Exit;
  { Keep unfamiliar prefixes and future versions. This is not a full parser. Recognize only the v1
    prefixes and size bounds written by config.rs and record/prefs.rs. }
  if not FileSize(Path, Size) or (Size <= 0) or (Size > Limit) then Exit;
  if not LoadStringsFromFile(Path, Lines) or (GetArrayLength(Lines) < 3) then Exit;
  if ((Lines[0] = 'version=1') or ((Second = 'format=') and
      ((Lines[0] = 'version=2') or (Lines[0] = 'version=3')))) and
     (Pos(Second, Lines[1]) = 1) and
     (Pos(Third, Lines[2]) = 1) then Result := DeleteFile(Path);
end;

function InitializeUninstall: Boolean;
var
  Problem: String;
begin
  Problem := CheckProcesses;
  if not SafeDestination(ExpandConstant('{app}'), True) then Problem := CustomMessage('BadPath');
  if not JournalAbsent(ExpandConstant('{app}')) then Problem := CustomMessage('Repair');
  Result := Problem = '';
  if not Result then SuppressibleMsgBox(Problem, mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  I, CleanupResult: Integer;
  Kept: Boolean;
  Profile: String;
begin
  if CurUninstallStep <> usUninstall then Exit;
  Kept := False;
  for I := 0 to DesktopIndex do
    if not RemoveOwnLink(I) then Kept := True;
  if SafeFolder(ExpandConstant('{#Menu}')) then RemoveDir(ExpandConstant('{#Menu}'));

  if not IsAdminInstallMode then begin
    { Never launch user-writable binaries from an elevated uninstaller. }
    if not IsAdmin then begin
      if not Exec(ExpandConstant('{app}\kirizen-recorder.exe'), '--cleanup-recordings',
                  '', SW_HIDE, ewWaitUntilTerminated, CleanupResult) or
         (CleanupResult <> 0) then Kept := True;
      if not Exec(ExpandConstant('{app}\kirizen.exe'), '--forget-notifications',
                  '', SW_HIDE, ewWaitUntilTerminated, CleanupResult) or
         (CleanupResult <> 0) then Kept := True;
    end;
    if not RemoveStartup then Kept := True;
    if UninstallSilent then Exit;
    Profile := ExpandConstant('{localappdata}\Kirizen');
    if SafeFolder(Profile) and DirExists(Profile) and
       (SuppressibleMsgBox(FmtMessage(CustomMessage('RemovePreferences'), [Profile]),
         mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES) then begin
      if not RemovePreference(Profile + '\settings.ini', 32768, 'language=', 'theme=') then Kept := True;
      if not RemovePreference(Profile + '\recorder.ini', 16384, 'format=', 'mp4=') then Kept := True;
    end;
  end;
  if Kept then SuppressibleMsgBox(CustomMessage('Kept'), mbInformation, MB_OK, IDOK);
end;
