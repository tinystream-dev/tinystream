; SPDX-License-Identifier: AGPL-3.0-or-later
;
; The server's Windows installer, for the signed-in user alone, like the server's own data:
;
;   makensis -DVERSION=<version> -DSOURCE=<dir> -DICON=<ico> -DOUTFILE=<setup.exe> installer.nsi
;
; SOURCE is the portable zip's folder. Installing adds the server to the Start menu and to Installed
; apps, and, if asked, starts it whenever the user signs in; uninstalling takes all of that away
; again, but leaves the server's config, database and cache.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include LogicLib.nsh
!include MUI2.nsh
!include Sections.nsh
!include x64.nsh

!define ID "org.getcobia.server"
!define EXE "cobia.exe"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"

; VIProductVersion wants four numbers, so 0.42.0-abcdef0 becomes 0.42.0.0.
!searchparse "${VERSION}" "" MAJOR "." MINOR "." PATCH
!searchparse "${PATCH}-" "" PATCH "-"

Name "Cobia server"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\cobia-server"
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"
BrandingText "Cobia ${VERSION}"

VIProductVersion "${MAJOR}.${MINOR}.${PATCH}.0"
VIAddVersionKey "ProductName" "Cobia server"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "Cobia server installer"
VIAddVersionKey "LegalCopyright" "GNU Affero General Public License version 3 or later"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Start the server"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!macro Closed
    retry:
    IfFileExists "$INSTDIR\${EXE}" 0 done
    ClearErrors
    FileOpen $0 "$INSTDIR\${EXE}" a
    IfErrors locked
    FileClose $0
    Goto done
    locked:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Cannot update ${EXE}. Stop the Cobia server if it is running, then retry." /SD IDCANCEL IDRETRY retry
    Abort
    done:
!macroend

Section "Cobia server" server
    SectionIn RO
    !insertmacro Closed
    SetOutPath "$INSTDIR"
    File "${SOURCE}\${EXE}"
    File "${SOURCE}\LICENSE"
    File "${SOURCE}\THIRD_PARTY_LICENSES"
    File "${SOURCE}\README.md"
    WriteUninstaller "$INSTDIR\uninstall.exe"

    CreateShortCut "$SMPROGRAMS\Cobia server.lnk" "$INSTDIR\${EXE}"
    Delete "$SMSTARTUP\Cobia server.lnk"

    WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Cobia server"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" '"$INSTDIR\uninstall.exe",0'
    WriteRegStr HKCU "${UNINSTALL}" "Publisher" "Cobia"
    WriteRegStr HKCU "${UNINSTALL}" "URLInfoAbout" "https://github.com/getcobia/cobia"
    WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
    SectionGetSize ${server} $0
    WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" $0
SectionEnd

Section /o "Start when I sign in" startup
    CreateShortCut "$SMSTARTUP\Cobia server.lnk" "$INSTDIR\${EXE}" "" "" 0 SW_SHOWMINIMIZED
SectionEnd

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "Cobia needs 64-bit Windows." /SD IDOK
        Abort
    ${EndIf}
    !insertmacro Closed
    ${If} ${FileExists} "$SMSTARTUP\Cobia server.lnk"
        !insertmacro SelectSection ${startup}
    ${EndIf}
FunctionEnd

Function un.onInit
    !insertmacro Closed
FunctionEnd

Section "Uninstall"
    Delete "$SMPROGRAMS\Cobia server.lnk"
    Delete "$SMSTARTUP\Cobia server.lnk"
    DeleteRegKey HKCU "${UNINSTALL}"

    Delete "$INSTDIR\${EXE}"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\THIRD_PARTY_LICENSES"
    Delete "$INSTDIR\README.md"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
