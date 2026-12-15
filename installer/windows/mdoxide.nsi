!ifndef VERSION
  !error "VERSION is required; pass /DVERSION=<version>"
!endif
!ifndef ARCH
!define ARCH "x64"
!endif
!ifndef BIN_DIR
!define BIN_DIR "x86_64-pc-windows-msvc/release"
!endif

!define APPNAME "MDOxide"
!define EXE "mdoxide.exe"
; NSIS resolves relative paths from this script's directory.
!define PROJECT_ROOT "..\.."

; Keep x64 and ARM64 installs side by side.
!if "${ARCH}" == "arm64"
  !define APP_LABEL "MDOxide (ARM64)"
  !define INSTALL_DIR_NAME "MDOxide ARM64"
  !define REG_KEY "MDOxide-ARM64"
!else
  !define APP_LABEL "MDOxide"
  !define INSTALL_DIR_NAME "MDOxide"
  !define REG_KEY "MDOxide"
!endif

!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${REG_KEY}"

Name "${APP_LABEL}"
OutFile "${PROJECT_ROOT}\dist\MDOxide-${VERSION}-${ARCH}-setup.exe"
Unicode true
InstallDir "$PROGRAMFILES64\${INSTALL_DIR_NAME}"
InstallDirRegKey HKLM "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel admin

Page directory
Page instfiles

; Input $R0 = old UninstallString ("<dir>\uninstall.exe").
; Output $R0 = <dir>, or "" when the value is not in that format.
; Uses only core NSIS string commands so no extra header is required.
Function ExtractInstallDir
  StrLen $R2 $R0
  IntCmp $R2 14 extract_short extract_short extract_enough
  extract_short:
    StrCpy $R0 ""
    Return
  extract_enough:
    IntOp $R3 $R2 - 14
    StrCpy $R1 $R0 14 $R3
    StrCmp $R1 "\uninstall.exe" extract_ok extract_bad
  extract_ok:
    StrCpy $R0 $R0 $R3
    Return
  extract_bad:
    StrCpy $R0 ""
    Return
FunctionEnd

Function .onInit
  ; Upgrade from versions without InstallLocation: derive the previous
  ; directory from UninstallString so the custom install path is remembered.
  ReadRegStr $R0 HKLM "${UNINST_KEY}" "InstallLocation"
  StrCmp $R0 "" 0 on_init_done
  ReadRegStr $R0 HKLM "${UNINST_KEY}" "UninstallString"
  StrCmp $R0 "" on_init_done
  Call ExtractInstallDir
  StrCmp $R0 "" on_init_done
  StrCpy $INSTDIR $R0
  on_init_done:
FunctionEnd

Section "Install"
  ; Remember the previous architecture's install location so upgrades keep
  ; the user's custom directory and do not leave stale files behind.
  ReadRegStr $R0 HKLM "${UNINST_KEY}" "InstallLocation"
  StrCmp $R0 "" 0 have_old_dir
  ReadRegStr $R0 HKLM "${UNINST_KEY}" "UninstallString"
  StrCmp $R0 "" skip_old_cleanup
  Call ExtractInstallDir
  have_old_dir:
  StrCmp $R0 "" skip_old_cleanup
  StrCmp $R0 $INSTDIR skip_old_cleanup
    Delete "$R0\${EXE}"
    Delete "$R0\uninstall.exe"
    RMDir "$R0"
  skip_old_cleanup:

  SetOutPath "$INSTDIR"
  File "${PROJECT_ROOT}\target\${BIN_DIR}\${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortcut "$DESKTOP\${APP_LABEL}.lnk" "$INSTDIR\${EXE}"
  CreateDirectory "$SMPROGRAMS\${APP_LABEL}"
  CreateShortcut "$SMPROGRAMS\${APP_LABEL}\${APP_LABEL}.lnk" "$INSTDIR\${EXE}"
  CreateShortcut "$SMPROGRAMS\${APP_LABEL}\Uninstall.lnk" "$INSTDIR\uninstall.exe"

  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_LABEL}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$DESKTOP\${APP_LABEL}.lnk"
  Delete "$SMPROGRAMS\${APP_LABEL}\${APP_LABEL}.lnk"
  Delete "$SMPROGRAMS\${APP_LABEL}\Uninstall.lnk"
  RMDir "$SMPROGRAMS\${APP_LABEL}"
  RMDir "$INSTDIR"
  DeleteRegValue HKLM "${UNINST_KEY}" "InstallLocation"
  DeleteRegKey HKLM "${UNINST_KEY}"
SectionEnd
