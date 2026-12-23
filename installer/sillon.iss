; Installateur de Sillon. Compiler avec Inno Setup 6 : ISCC.exe installer\sillon.iss
#define AppVersion "0.1.1"
#ifndef ExePath
  #define ExePath "..\dist\Sillon.exe"
#endif
#ifndef Mutex
  #define Mutex "Local\SillonRunning"
#endif
#ifndef OutDir
  #define OutDir "..\dist"
#endif

[Setup]
AppId={{8C0C2F1B-5E0A-4C7E-9B52-6D1B7C3A54E1}
AppName=Sillon
AppVersion={#AppVersion}
AppPublisher=Sillon
DefaultDirName={autopf}\Sillon
DisableProgramGroupPage=yes
; Installation pour l'utilisateur seul, sans droits administrateur.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
AppMutex={#Mutex}
SetupIconFile=..\assets\sillon.ico
UninstallDisplayIcon={app}\Sillon.exe
OutputDir={#OutDir}
OutputBaseFilename=Sillon-Installation-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; DestName: "Sillon.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Sillon"; Filename: "{app}\Sillon.exe"
Name: "{autodesktop}\Sillon"; Filename: "{app}\Sillon.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Sillon.exe"; Description: "{cm:LaunchProgram,Sillon}"; Flags: nowait postinstall skipifsilent

[Code]
const
  WebView2Key = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

function HasWebView2: Boolean;
var
  V: String;
begin
  Result :=
    (RegQueryStringValue(HKLM32, 'SOFTWARE\' + WebView2Key, 'pv', V) and (V <> '') and (V <> '0.0.0.0')) or
    (RegQueryStringValue(HKCU, 'Software\' + WebView2Key, 'pv', V) and (V <> '') and (V <> '0.0.0.0'));
end;

function InitializeSetup: Boolean;
var
  Code: Integer;
begin
  Result := HasWebView2;
  if not Result then
    if MsgBox('Sillon a besoin de Microsoft Edge WebView2, absent de ce PC.' + #13#10 +
      'Ouvrir la page de téléchargement de Microsoft ?', mbConfirmation, MB_YESNO) = IDYES then
      ShellExec('open', 'https://developer.microsoft.com/microsoft-edge/webview2/', '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usPostUninstall then
    if DirExists(ExpandConstant('{localappdata}\Sillon')) then
      if SuppressibleMsgBox('Supprimer aussi les réglages et la connexion au compte Google enregistrés sur ce PC ?',
        mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
        DelTree(ExpandConstant('{localappdata}\Sillon'), True, True, True);
end;
