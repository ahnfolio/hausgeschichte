; Installationsprogramm für Windows (Inno Setup 6): Hausgeschichte-Setup.exe.
;   iscc /DVersion=0.2.1 packaging\windows\hausgeschichte.iss  → target\Hausgeschichte-Setup.exe
; Erwartet target\release\hausgeschichte-app.exe. Installiert nur für die angemeldete Person (keine
; Administratorrechte). Das Deinstallieren entfernt nur das Programm: Einstellungen
; (%APPDATA%\Hausgeschichte) und die Projekte bleiben.

#ifndef Version
  #error Version fehlt: iscc /DVersion=x.y.z
#endif

[Setup]
; Nie ändern: Daran erkennt Windows eine neue Fassung desselben Programms.
AppId={{723CD838-AA24-4FA2-B964-D6FE8DAAC1CF}
AppName=Hausgeschichte
AppVersion={#Version}
AppVerName=Hausgeschichte {#Version}
AppPublisher=Hausgeschichte
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Hausgeschichte
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SourceDir=..\..
OutputDir=target
OutputBaseFilename=Hausgeschichte-Setup
SetupIconFile=packaging\windows\hausgeschichte.ico
UninstallDisplayIcon={app}\Hausgeschichte.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
; Läuft Hausgeschichte noch, bitten Installation und Deinstallation darum, es zu schließen (Name
; aus crates/app/src/main.rs). Selbst schließen sie es nicht: Eine Eingabe kann noch offen sein.
; Mit /AKTUALISIEREN (aus Hausgeschichte selbst, siehe aktualisierung/einbau.rs) wartet das Setup
; darauf und startet Hausgeschichte danach wieder; siehe [Code].
AppMutex=Hausgeschichte-laeuft
CloseApplications=no
; Deutsch oder Englisch nach der Sprache von Windows; gefragt wird nur, wenn es keine von beiden ist.
; Eine Aktualisierung behält die Sprache der ersten Installation.
ShowLanguageDialog=auto

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
de.NochOffen=Es ist noch ein Fenster von Hausgeschichte offen. Bitte schließe es und klicke dann auf „OK“. Mit „Abbrechen“ bleibt die alte Fassung.
en.NochOffen=A Hausgeschichte window is still open. Please close it and then click “OK”. “Cancel” keeps the old version.
de.KiBenutzt=Ein KI-Programm benutzt Hausgeschichte gerade. Bitte beende es (zum Beispiel Claude Desktop) und klicke dann auf „OK“.
en.KiBenutzt=An AI program is currently using Hausgeschichte. Please quit it (for example Claude Desktop) and then click “OK”.

[Tasks]
Name: "schreibtisch"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "target\release\hausgeschichte-app.exe"; DestDir: "{app}"; DestName: "Hausgeschichte.exe"; Flags: ignoreversion
Source: "crates\gestalt\assets\fonts\OFL.txt"; DestDir: "{app}"; DestName: "OFL-Schriften.txt"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "packaging\FREMDLIZENZEN.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Hausgeschichte"; Filename: "{app}\Hausgeschichte.exe"
Name: "{autodesktop}\Hausgeschichte"; Filename: "{app}\Hausgeschichte.exe"; Tasks: schreibtisch

[UninstallDelete]
Type: files; Name: "{app}\Hausgeschichte.alt-*.exe"

[Run]
Filename: "{app}\Hausgeschichte.exe"; Description: "{cm:LaunchProgram,Hausgeschichte}"; Flags: nowait postinstall skipifsilent

[Code]
const
  Fenster = 'Hausgeschichte-laeuft';
  // Hausgeschichte im Hintergrund für ein KI-Programm (hausgeschichte --mcp)
  KI = 'Hausgeschichte-ki-laeuft';

var
  Beiseite: String;
  Fertig: Boolean;

function Aktualisieren: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/AKTUALISIEREN') = 0 then
      Result := True;
end;

// Läuft vor der Prüfung von AppMutex: Hausgeschichte schließt sich gerade. Ist es nach 15 Sekunden
// noch da, hat der Nutzer ein zweites Fenster offen.
function InitializeSetup: Boolean;
var
  I: Integer;
begin
  Result := True;
  if not Aktualisieren then
    Exit;
  while Result do
  begin
    for I := 1 to 60 do
    begin
      if not CheckForMutexes(Fenster) then
        Exit;
      Sleep(250);
    end;
    Result := MsgBox(CustomMessage('NochOffen'),
      mbInformation, MB_OKCANCEL) = IDOK;
  end;
end;

// Beiseitegelegte Fassungen, die kein KI-Programm mehr benutzt. Erst wenn die neue liegt:
// Bis dahin kann die eben beiseitegelegte die einzige sein.
procedure Aufraeumen;
var
  Fund: TFindRec;
begin
  if FindFirst(ExpandConstant('{app}\Hausgeschichte.alt-*.exe'), Fund) then
  begin
    repeat
      DeleteFile(ExpandConstant('{app}\') + Fund.Name);
    until not FindNext(Fund);
    FindClose(Fund);
  end;
end;

// Eine laufende Hausgeschichte.exe lässt sich nicht überschreiben, aber umbenennen. Offen kann hier
// nur noch die eines KI-Programms sein; es nimmt die neue nach seinem nächsten Neustart.
procedure CurStepChanged(CurStep: TSetupStep);
var
  Exe: String;
  I: Integer;
begin
  if CurStep = ssInstall then
  begin
    Exe := ExpandConstant('{app}\Hausgeschichte.exe');
    if CheckForMutexes(KI) and FileExists(Exe) then
      for I := 1 to 99 do
      begin
        Beiseite := ExpandConstant('{app}\Hausgeschichte.alt-') + IntToStr(I) + '.exe';
        if not FileExists(Beiseite) and RenameFile(Exe, Beiseite) then
          Break;
        Beiseite := '';
      end;
  end;
  if CurStep = ssPostInstall then
  begin
    Fertig := True;
    Aufraeumen;
  end;
end;

procedure DeinitializeSetup;
var
  Exe: String;
  Code: Integer;
begin
  if not Fertig and (Beiseite <> '') then
  begin
    Exe := ExpandConstant('{app}\Hausgeschichte.exe');
    DeleteFile(Exe);
    RenameFile(Beiseite, Exe);
  end;
  // Neu oder, wenn es nicht ging, die alte Fassung ({app} gibt es dann vielleicht nicht).
  if Aktualisieren then
  begin
    Exe := ExpandConstant('{param:PROGRAMM|{localappdata}\Programs\Hausgeschichte\Hausgeschichte.exe}');
    if Fertig then
      Exe := ExpandConstant('{app}\Hausgeschichte.exe');
    Exec(Exe, '', '', SW_SHOWNORMAL, ewNoWait, Code);
  end;
end;

function InitializeUninstall: Boolean;
begin
  Result := True;
  while Result and CheckForMutexes(KI) do
    Result := SuppressibleMsgBox(CustomMessage('KiBenutzt'),
      mbError, MB_OKCANCEL, IDCANCEL) = IDOK;
end;
