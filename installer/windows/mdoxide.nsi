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
RequestExecutionLevel admin

Page directory
Page instfiles

; Input $R0 = old UninstallString (optionally quoted, "<dir>\uninstall.exe").
; Output $R0 = <dir>, or "" when the value is not in that format.
; Uses only core NSIS string commands so no extra header is required.
Function ExtractInstallDir
  StrCpy $R1 $R0 1
  StrCmp $R1 '$\"' 0 extract_check_tail_quote
    StrCpy $R0 $R0 "" 1
  extract_check_tail_quote:
  StrLen $R2 $R0
  IntCmp $R2 1 extract_short extract_short
  IntOp $R3 $R2 - 1
  StrCpy $R1 $R0 1 $R3
  StrCmp $R1 '$\"' 0 extract_check_suffix
    StrCpy $R0 $R0 $R3
  extract_check_suffix:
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

; Output $R0 = previous install directory from 64-bit or legacy 32-bit registry view, or "".
; Always restores SetRegView 64 before returning.
Function ReadPrevInstallDir
  SetRegView 64
  ReadRegStr $R0 HKLM "${UNINST_KEY}" "InstallLocation"
  StrCmp $R0 "" 0 prev_dir_done
  ReadRegStr $R0 HKLM "${UNINST_KEY}" "UninstallString"
  StrCmp $R0 "" try_wow64_view
  Call ExtractInstallDir
  StrCmp $R0 "" try_wow64_view prev_dir_done

  try_wow64_view:
  SetRegView 32
  ReadRegStr $R0 HKLM "${UNINST_KEY}" "InstallLocation"
  StrCmp $R0 "" 0 prev_dir_restore_64
  ReadRegStr $R0 HKLM "${UNINST_KEY}" "UninstallString"
  StrCmp $R0 "" prev_dir_restore_64
  Call ExtractInstallDir

  prev_dir_restore_64:
  SetRegView 64
  prev_dir_done:
FunctionEnd

Function .onInit
  SetRegView 64
  SetShellVarContext all
  ; Upgrade from 64-bit or legacy 32-bit (WOW6432Node) installs: remember the
  ; previous directory so custom install paths are preserved.
  Call ReadPrevInstallDir
  StrCmp $R0 "" on_init_done
  StrCpy $INSTDIR $R0
  on_init_done:
FunctionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
FunctionEnd

Section "Install"
  SetRegView 64
  SetShellVarContext all

  ; Remember the previous install location so upgrades keep the user's custom
  ; directory and do not leave stale files behind.
  Call ReadPrevInstallDir

  ; Ensure target binary is not locked by a running MDOxide instance.
  retry_instdir_lock:
  IfFileExists "$INSTDIR\${EXE}" 0 instdir_unlocked
    ClearErrors
    FileOpen $0 "$INSTDIR\${EXE}" a
    IfErrors 0 instdir_close_ok
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP_LABEL} is currently running. Please close it and click Retry to continue, or Cancel to abort installation." IDRETRY retry_instdir_lock
    Abort
  instdir_close_ok:
    FileClose $0
  instdir_unlocked:

  StrCmp $R0 "" skip_old_cleanup
  StrCmp $R0 $INSTDIR skip_old_cleanup
  retry_olddir_lock:
  IfFileExists "$R0\${EXE}" 0 olddir_unlocked
    ClearErrors
    FileOpen $0 "$R0\${EXE}" a
    IfErrors 0 olddir_close_ok
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP_LABEL} is currently running from $R0. Please close it and click Retry to continue, or Cancel to abort installation." IDRETRY retry_olddir_lock
    Abort
  olddir_close_ok:
    FileClose $0
  olddir_unlocked:
    Delete "$R0\${EXE}"
    Delete "$R0\uninstall.exe"
    RMDir "$R0"
  skip_old_cleanup:

  SetOutPath "$INSTDIR"
  File "${PROJECT_ROOT}\target\${BIN_DIR}\${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  SetShellVarContext all
  CreateShortcut "$DESKTOP\${APP_LABEL}.lnk" "$INSTDIR\${EXE}"
  CreateDirectory "$SMPROGRAMS\${APP_LABEL}"
  CreateShortcut "$SMPROGRAMS\${APP_LABEL}\${APP_LABEL}.lnk" "$INSTDIR\${EXE}"
  CreateShortcut "$SMPROGRAMS\${APP_LABEL}\Uninstall.lnk" "$INSTDIR\uninstall.exe"

  ; Clean up any legacy per-user shortcuts left by earlier installers.
  SetShellVarContext current
  Delete "$DESKTOP\${APP_LABEL}.lnk"
  Delete "$SMPROGRAMS\${APP_LABEL}\${APP_LABEL}.lnk"
  Delete "$SMPROGRAMS\${APP_LABEL}\Uninstall.lnk"
  RMDir "$SMPROGRAMS\${APP_LABEL}"
  SetShellVarContext all

  SetRegView 64
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_LABEL}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '$\"$INSTDIR\uninstall.exe$\"'
  WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '$\"$INSTDIR\uninstall.exe$\" /S'
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${EXE},0"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${APPNAME}"
  WriteRegStr HKLM "${UNINST_KEY}" "URLInfoAbout" "https://github.com/wenyinos/mdoxide"
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1

  ; Estimate installed size in KB using core NSIS file commands.
  ClearErrors
  FileOpen $0 "$INSTDIR\${EXE}" r
  IfErrors skip_est_size
    FileSeek $0 0 END $1
    FileClose $0
    IntOp $1 $1 / 1024
    WriteRegDWORD HKLM "${UNINST_KEY}" "EstimatedSize" $1
  skip_est_size:

  ; Remove legacy 32-bit WOW6432Node uninstall entry if present.
  SetRegView 32
  DeleteRegKey HKLM "${UNINST_KEY}"
  SetRegView 64
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\uninstall.exe"

  SetShellVarContext all
  Delete "$DESKTOP\${APP_LABEL}.lnk"
  Delete "$SMPROGRAMS\${APP_LABEL}\${APP_LABEL}.lnk"
  Delete "$SMPROGRAMS\${APP_LABEL}\Uninstall.lnk"
  RMDir "$SMPROGRAMS\${APP_LABEL}"

  ; Defensively clean up any legacy per-user shortcuts.
  SetShellVarContext current
  Delete "$DESKTOP\${APP_LABEL}.lnk"
  Delete "$SMPROGRAMS\${APP_LABEL}\${APP_LABEL}.lnk"
  Delete "$SMPROGRAMS\${APP_LABEL}\Uninstall.lnk"
  RMDir "$SMPROGRAMS\${APP_LABEL}"
  SetShellVarContext all

  RMDir "$INSTDIR"

  SetRegView 64
  DeleteRegValue HKLM "${UNINST_KEY}" "InstallLocation"
  DeleteRegKey HKLM "${UNINST_KEY}"
  SetRegView 32
  DeleteRegKey HKLM "${UNINST_KEY}"
  SetRegView 64
SectionEnd
