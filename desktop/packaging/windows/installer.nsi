; SPDX-License-Identifier: AGPL-3.0-or-later
;
; The desktop app's Windows installer, for the signed-in user alone, so it never asks for an
; administrator:
;
;   makensis -DVERSION=<version> -DSOURCE=<dir> -DICON=<ico> -DOUTFILE=<setup.exe> installer.nsi
;
; SOURCE is the portable zip's folder. Installing adds the app to the Start menu and to Installed
; apps, and claims tinystream:// links the way the app's first start would; uninstalling takes all of
; that away again, but leaves the servers, settings and sign-ins the app keeps elsewhere.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include LogicLib.nsh
!include MUI2.nsh
!include x64.nsh

!define ID "dev.tinystream.app"
!define EXE "tinystream-desktop.exe"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
!define SCHEME "Software\Classes\tinystream"

; VIProductVersion wants four numbers, so 0.42.0-abcdef0 becomes 0.42.0.0.
!searchparse "${VERSION}" "" MAJOR "." MINOR "." PATCH
!searchparse "${PATCH}-" "" PATCH "-"

Name "tinystream"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\tinystream"
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"
BrandingText "tinystream ${VERSION}"

VIProductVersion "${MAJOR}.${MINOR}.${PATCH}.0"
VIAddVersionKey "ProductName" "tinystream"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "tinystream installer"
VIAddVersionKey "LegalCopyright" "GNU Affero General Public License version 3 or later"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Open tinystream"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; The app's tray icon lives on a hidden window of this class while it runs.
!macro Closed
    retry:
    FindWindow $0 "tinystream-shell"
    StrCmp $0 0 done
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "tinystream is running. Quit it from its tray icon, then retry." /SD IDCANCEL IDRETRY retry
    Abort
    done:
!macroend

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "tinystream needs 64-bit Windows." /SD IDOK
        Abort
    ${EndIf}
    !insertmacro Closed
FunctionEnd

Function un.onInit
    !insertmacro Closed
FunctionEnd

Section
    SetOutPath "$INSTDIR"
    File "${SOURCE}\${EXE}"
    File "${SOURCE}\LICENSE"
    File "${SOURCE}\THIRD_PARTY_LICENSES"
    File "${SOURCE}\README.md"
    WriteUninstaller "$INSTDIR\uninstall.exe"

    CreateShortCut "$SMPROGRAMS\tinystream.lnk" "$INSTDIR\${EXE}"

    WriteRegStr HKCU "${SCHEME}" "" "URL:tinystream"
    WriteRegStr HKCU "${SCHEME}" "URL Protocol" ""
    WriteRegStr HKCU "${SCHEME}\DefaultIcon" "" '"$INSTDIR\${EXE}",0'
    WriteRegStr HKCU "${SCHEME}\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'

    WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "tinystream"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" '"$INSTDIR\${EXE}",0'
    WriteRegStr HKCU "${UNINSTALL}" "Publisher" "tinystream"
    WriteRegStr HKCU "${UNINSTALL}" "URLInfoAbout" "https://github.com/tinystream-dev/tinystream"
    WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
    SectionGetSize 0 $0
    WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" $0
SectionEnd

Section "Uninstall"
    Delete "$SMPROGRAMS\tinystream.lnk"

    ; A portable copy started since then owns the links now; they stay its.
    ReadRegStr $0 HKCU "${SCHEME}\shell\open\command" ""
    ${If} $0 == '"$INSTDIR\${EXE}" "%1"'
        DeleteRegKey HKCU "${SCHEME}"
        DeleteRegKey HKCU "Software\Classes\AppUserModelId\${ID}"
    ${EndIf}
    DeleteRegKey HKCU "${UNINSTALL}"

    Delete "$INSTDIR\${EXE}"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\THIRD_PARTY_LICENSES"
    Delete "$INSTDIR\README.md"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
