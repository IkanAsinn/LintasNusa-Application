; The installer of Lintas Nusa, for Inno Setup 6.7. See docs/RELEASE.md.
;
;   ISCC /DVersion=0.1.0 /DGame=FOLDER /DMaps=FOLDER /DDownloads=FILE installer.iss
;
; Game: the exported game. Maps: folders of the packed maps that come with it.
; Downloads: the [Files] lines that maps.py writes for the other maps.

#ifndef Version
  #error Give /DVersion, /DGame, /DMaps and /DDownloads
#endif

; Has only #define and [Files], so it can stand here.
#include Downloads

[Setup]
; Never change this: it is how an update finds the installed game.
AppId={{6B7C2D0E-4E0B-4C53-9B1C-2F6C4C1E5D7A}
AppName=Lintas Nusa
AppVersion={#Version}
AppVerName=Lintas Nusa {#Version}
AppPublisher=Lintas Nusa
AppPublisherURL=https://github.com/IkanAsinn/LintasNusa-Application
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Lintas Nusa
DisableProgramGroupPage=yes
DisableDirPage=no
; No administrator needed. Who wants it for all users can choose so.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern dynamic
SetupIconFile=..\..\godot\icon.ico
WizardSmallImageFile=wizard.png
UninstallDisplayIcon={app}\LintasNusa.exe
UninstallDisplayName=Lintas Nusa
OutputBaseFilename=LintasNusa-Setup-{#Version}
Compression=lzma2/normal
SolidCompression=no
; The language of Windows, or Indonesian.
ShowLanguageDialog=auto
AlwaysShowComponentsList=yes

[Languages]
Name: "id"; MessagesFile: "Indonesian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
id.FullType=Lengkap: seluruh Jawa dan Sumatera
en.FullType=Full: all of Java and Sumatra
id.SmallType=Ringkas: tanpa unduhan tambahan
en.SmallType=Small: no further downloads
id.CustomType=Pilih sendiri
en.CustomType=Custom
id.GamePart=Game, dengan peta Merak-Jakarta, Bakauheni-Bandar Lampung, dan Sitinjau Lauik
en.GamePart=The game, with Merak-Jakarta, Bakauheni-Bandar Lampung and Sitinjau Lauik
id.JavaPart=Seluruh Jawa (diunduh saat memasang)
en.JavaPart=All of Java (downloaded during setup)
id.SumatraPart=Seluruh Sumatera (diunduh saat memasang)
en.SumatraPart=All of Sumatra (downloaded during setup)

[Types]
Name: "full"; Description: "{cm:FullType}"
Name: "small"; Description: "{cm:SmallType}"
Name: "custom"; Description: "{cm:CustomType}"; Flags: iscustom

[Components]
Name: "game"; Description: "{cm:GamePart}"; Types: full small custom; Flags: fixed
; Inno does not count files with a Check.
Name: "java"; Description: "{cm:JavaPart}"; Types: full; ExtraDiskSpaceRequired: {#Size_java}
Name: "sumatra"; Description: "{cm:SumatraPart}"; Types: full; ExtraDiskSpaceRequired: {#Size_sumatra}

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Game}\*"; DestDir: "{app}"; Components: game; Flags: ignoreversion recursesubdirs
; Compressed already.
Source: "{#Maps}\*"; DestDir: "{app}\maps"; Components: game; Flags: ignoreversion recursesubdirs nocompression
Source: "..\..\ASSETS.md"; DestDir: "{app}"; Components: game; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Lintas Nusa"; Filename: "{app}\LintasNusa.exe"
Name: "{autodesktop}\Lintas Nusa"; Filename: "{app}\LintasNusa.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\LintasNusa.exe"; Description: "{cm:LaunchProgram,Lintas Nusa}"; Flags: nowait postinstall skipifsilent

[Code]
{ A file of a map that is there already is not downloaded again, so an update,
  or a second try after a lost connection, is quick. }
function IsMissing(Name, Hash: String): Boolean;
var
  Path: String;
begin
  Path := ExpandConstant('{app}\maps\') + Name;
  Result := not FileExists(Path);
  if not Result then
    Result := CompareText(GetSHA256OfFile(Path), Hash) <> 0;
end;
