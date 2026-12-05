; The Windows installer (windows-release, P73, P74): Inno Setup 6,
; per user, no password — into the user's own Programs folder, a
; Start-menu entry, Inno's own uninstaller, and no question about
; starting at login: the setup wizard's Start with Windows page owns
; that (W10), and the uninstaller removes the entry it wrote (the
; [Registry] section). The version is a preprocessor token the
; release workflow defines; the default below keeps local compiles
; honest, and the dry run is the proof of what the compiler accepts.

#ifndef DropTermVersion
#define DropTermVersion "0.0.0-dev"
#endif

; The repo root, relative to this script's folder: the files the
; installer carries come from the tree the workflow cloned. Deliberately
; NOT SourcePath: ISPP predefines that as the script's own directory,
; so `#ifndef SourcePath` never fires and the default is dead — the
; 2026-12-05 dry run resolved res\packaging\windows\target\... instead
; of the repo's target (Inno's predefined-variables reference).
#ifndef DropTermRoot
#define DropTermRoot "..\..\.."
#endif

[Setup]
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\DropTerm
AppId=io.github.l1br3_io.dropterm
AppName=DropTerm
AppVersion={#DropTermVersion}
AppPublisher=l1br3
; Beside the script, where the release workflow's upload glob looks
; (Inno's default is an Output/ subfolder under it).
OutputDir=.
OutputBaseFilename=DropTerm-Setup-{#DropTermVersion}
DisableProgramGroupPage=yes

[Icons]
; The Start-menu entry (the user's own, under PrivilegesRequired=lowest).
Name: "{group}\DropTerm"; Filename: "{app}\dropterm.exe"

[Registry]
; Not written here — the setup wizard's Start with Windows page owns
; the Run entry (W10). This entry only removes it on uninstall, by
; its name in the current user's hive (windows-hotkey, P57), and
; leaves every other value in the key alone.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "DropTerm"; Flags: uninsdeletevalue

[Files]
; The program, built by the release workflow's cargo step.
Source: "{#DropTermRoot}\target\release\dropterm.exe"; DestDir: "{app}"
; The optional extended completions, written beside themselves under
; %LOCALAPPDATA% in the folder the binary reads
; (core/terminal/suggest.rs, EXTENDED_FILE under data_local_dir()).
Source: "{#DropTermRoot}\data\completions-extended.toml"; DestDir: "{localappdata}\io.github.l1br3_io.dropterm"
