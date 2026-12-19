<%
import os
import semver
import toml

with open(os.path.join(os.path.dirname(__file__), "..", "crates", "sango", "Cargo.toml")) as f:
    cargo_toml = toml.load(f)


version = semver.Version.parse(cargo_toml["package"]["version"])
# The build number: the n of a 0.9.4-n test build, 0 for a release.
_pre = str(version.prerelease or "").split("-")[0]
build = int(_pre) if _pre.isdigit() else 0

%>!define NAME "Sango"
!define REGPATH_UNINSTSUBKEY "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\<%text>$</%text>{NAME}"

; The app's 11 languages. With several loaded, NSIS picks the one
; matching the Windows display language (English otherwise).
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\English.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\German.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\SpanishInternational.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\French.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\Japanese.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\Dutch.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\PortugueseBR.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\Russian.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\Vietnamese.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\SimpChinese.nlf"
LoadLanguageFile "<%text>$</%text>{NSISDIR}\Contrib\Language files\TradChinese.nlf"

Name "<%text>$</%text>{NAME}"
Icon "icon.ico"
OutFile "installer.exe"

VIProductVersion "${version.major}.${version.minor}.${version.patch}.${build}"
VIAddVersionKey "ProductName" "<%text>$</%text>{NAME}"
VIAddVersionKey "FileVersion" "${version.major}.${version.minor}.${version.patch}.${build}"
VIAddVersionKey "FileDescription" "Sango Installer"
VIAddVersionKey "LegalCopyright" "© Copyright The Tango Developers and the Sango contributors"

SetCompressor /solid /final lzma
Unicode true
RequestExecutionLevel user
; No installer UI at all. First-install and auto-update (updater.rs
; spawns this exe detached, with no /S flag) both apply with zero
; visible window; the app itself is launched by .onInstSuccess, so the
; user still gets feedback. Manual uninstall stays interactive so the
; "delete config?" prompt is preserved.
SilentInstall silent
AutoCloseWindow true
ShowInstDetails nevershow
ShowUninstDetails nevershow
BrandingText " "

InstallDir ""
InstallDirRegKey HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "UninstallString"

!include LogicLib.nsh
!include WinCore.nsh
!include FileFunc.nsh

Function .onInit
    SetShellVarContext Current

    <%text>$</%text>{If} $INSTDIR == ""
        GetKnownFolderPath $INSTDIR <%text>$</%text>{FOLDERID_UserProgramFiles}
        StrCmp $INSTDIR "" 0 +2
        StrCpy $INSTDIR "$LocalAppData\\Programs"
        StrCpy $INSTDIR "$INSTDIR\\$(^Name)"
    <%text>$</%text>{EndIf}

    ; Clean up a prior install before laying down new files, so any
    ; component dropped between versions doesn't linger. Run the old
    ; uninstaller silently and synchronously: /S suppresses its UI (and
    ; the "delete config?" prompt, so settings survive an upgrade), and
    ; _?=$INSTDIR makes it run in place so ExecWait actually blocks
    ; until it finishes instead of returning while a self-copy in $TEMP
    ; races our file writes. Skipped on a fresh install.
    ;
    ; First every Sango window closes, forcibly (with what it started,
    ; such as ffmpeg): a running Sango holds sango.exe and its DLLs
    ; open, and a silent install skips a file it can't write without a
    ; word, which left the old build in place.
    nsExec::Exec 'taskkill /F /T /IM sango.exe'
    Pop $0
    Sleep 1000
    ; Copies a locked file was moved aside to on an earlier install.
    Delete "$INSTDIR\\*.old"
    IfFileExists "$INSTDIR\\uninstall.exe" 0 +2
        ExecWait '"$INSTDIR\\uninstall.exe" /S _?=$INSTDIR'
FunctionEnd

Function un.onInit
    SetShellVarContext Current
FunctionEnd

LangString MessageDeleteConfig <%text>$</%text>{LANG_ENGLISH} "Would you also like to delete configuration settings?"
LangString MessageDeleteConfig <%text>$</%text>{LANG_GERMAN} "Möchtest du auch die Einstellungen löschen?"
LangString MessageDeleteConfig <%text>$</%text>{LANG_SPANISHINTERNATIONAL} "¿También quieres eliminar la configuración?"
LangString MessageDeleteConfig <%text>$</%text>{LANG_FRENCH} "Voulez-vous également supprimer les paramètres de configuration ?"
LangString MessageDeleteConfig <%text>$</%text>{LANG_JAPANESE} "コンフィギュレーション設定も削除しますか？"
LangString MessageDeleteConfig <%text>$</%text>{LANG_DUTCH} "Wil je ook de instellingen verwijderen?"
LangString MessageDeleteConfig <%text>$</%text>{LANG_PORTUGUESEBR} "Deseja também excluir as configurações?"
LangString MessageDeleteConfig <%text>$</%text>{LANG_RUSSIAN} "Удалить также файл настроек?"
LangString MessageDeleteConfig <%text>$</%text>{LANG_VIETNAMESE} "Bạn có muốn xóa cả phần cài đặt không?"
LangString MessageDeleteConfig <%text>$</%text>{LANG_SIMPCHINESE} "您是否也想删除配置设置？"
LangString MessageDeleteConfig <%text>$</%text>{LANG_TRADCHINESE} "您是否也想刪除配置設置？"

Function un.onGUIInit
    MessageBox MB_YESNO "$(MessageDeleteConfig)" /SD IDNO IDYES true IDNO false
    true:
        ; Sango's own config only; Tango's files are never touched.
        Delete "$APPDATA\\Sango\\config.json"
    false:
FunctionEnd

Function .onInstSuccess
    Exec "$INSTDIR\\sango.exe"
FunctionEnd

; Lays down a file, replacing what is there even if something still
; holds it open: a locked file can't be deleted, but it can be renamed,
; so it moves aside (deleted at the next install or reboot) and the new
; one takes its name.
!macro ForceFile name
    Delete "$INSTDIR\\<%text>$</%text>{name}"
    IfFileExists "$INSTDIR\\<%text>$</%text>{name}" 0 +4
        Delete "$INSTDIR\\<%text>$</%text>{name}.old"
        Rename "$INSTDIR\\<%text>$</%text>{name}" "$INSTDIR\\<%text>$</%text>{name}.old"
        Delete /REBOOTOK "$INSTDIR\\<%text>$</%text>{name}.old"
    File "<%text>$</%text>{name}"
!macroend

Section
    SetDetailsPrint none
    SetOutPath $INSTDIR
    SetOverwrite on
    !insertmacro ForceFile "libEGL.dll"
    !insertmacro ForceFile "libGLESv2.dll"
    !insertmacro ForceFile "ffmpeg.exe"
    !insertmacro ForceFile "sango.exe"
    ; The LLVM-MinGW runtime a gnullvm build (the local build) needs
    ; beside sango.exe; an MSVC build has none, so they're optional.
    !if /FileExists "libc++.dll"
        !insertmacro ForceFile "libc++.dll"
    !endif
    !if /FileExists "libunwind.dll"
        !insertmacro ForceFile "libunwind.dll"
    !endif
    ; The Mods and Patches that ship with this build. The folder is
    ; replaced whole, so an update drops packages it no longer ships.
    RMDir /r "$INSTDIR\\mods"
    SetOutPath "$INSTDIR\\mods"
    File /nonfatal "mods\\*.sangomod"
    SetOutPath $INSTDIR
    WriteUninstaller "$INSTDIR\\uninstall.exe"
    WriteRegStr HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "DisplayName" "<%text>$</%text>{NAME}"
    WriteRegStr HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "DisplayIcon" "$INSTDIR\\sango.exe,0"
    WriteRegStr HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "Publisher" "The Sango contributors"
    WriteRegStr HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "InstallLocation" "$INSTDIR"

    IntFmt $0 "0x%08X" "${version.major}"
    WriteRegDWORD HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "VersionMajor" "$0"

    IntFmt $0 "0x%08X" "${version.minor}"
    WriteRegDWORD HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "VersionMinor" "$0"

    WriteRegStr HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "DisplayVersion" "${version}"
    WriteRegStr HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "UninstallString" '"$INSTDIR\\uninstall.exe"'
    WriteRegStr HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "QuietUninstallString" '"$INSTDIR\\uninstall.exe" /S'

    <%text>$</%text>{GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegDWORD HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "EstimatedSize" "$0"

    WriteRegDWORD HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "NoModify" 1
    WriteRegDWORD HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}" "NoRepair" 1
    ; sango://spectate/<code> links open Sango on that match (Sango
    ; registers the same itself at launch if it finds no working handler).
    WriteRegStr HKCU "Software\\Classes\\sango" "" "URL:Sango link"
    WriteRegStr HKCU "Software\\Classes\\sango" "URL Protocol" ""
    WriteRegStr HKCU "Software\\Classes\\sango\\DefaultIcon" "" '"$INSTDIR\\sango.exe",0'
    WriteRegStr HKCU "Software\\Classes\\sango\\shell\\open\\command" "" '"$INSTDIR\\sango.exe" "%1"'
    CreateShortcut "$SMPROGRAMS\\Sango.lnk" "$INSTDIR\\sango.exe"
    CreateShortcut "$DESKTOP\\Sango.lnk" "$INSTDIR\\sango.exe"
SectionEnd

Section "uninstall"
    SetDetailsPrint none
    Delete "$DESKTOP\\Sango.lnk"
    Delete "$SMPROGRAMS\\Sango.lnk"
    Delete "$INSTDIR\\libEGL.dll"
    Delete "$INSTDIR\\libGLESv2.dll"
    ; The melonDS core is linked into sango.exe now, but earlier versions
    ; installed it alongside; deleting a file that isn't there is a no-op,
    ; so this stays behind to clean up after them.
    Delete "$INSTDIR\\melonds_shim.dll"
    Delete "$INSTDIR\\ffmpeg.exe"
    Delete "$INSTDIR\\sango.exe"
    Delete "$INSTDIR\\libc++.dll"
    Delete "$INSTDIR\\libunwind.dll"
    Delete "$INSTDIR\\uninstall.exe"
    RMDir /r "$INSTDIR\\mods"
    RMDir $INSTDIR
    DeleteRegKey HKCU "<%text>$</%text>{REGPATH_UNINSTSUBKEY}"
    DeleteRegKey HKCU "Software\\Classes\\sango"
SectionEnd
