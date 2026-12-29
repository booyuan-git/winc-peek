; Winc Peek NSIS Installer Script (per-user, no UAC required)
Unicode True
!include "MUI2.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "0.2.0"
!endif
!ifndef STAGE_DIR
  !define STAGE_DIR "..\dist\stage"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\dist\WincPeek-Setup-x64.exe"
!endif

Name "Winc Peek ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\WincPeek"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "..\assets\winc-peek.ico"
!define MUI_UNICON "..\assets\winc-peek.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\winc-peek.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(LaunchWincPeek)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

LangString LaunchWincPeek ${LANG_ENGLISH} "Launch Winc Peek now"
LangString LaunchWincPeek ${LANG_SIMPCHINESE} "立即启动 Winc Peek"
LangString UninstallLink ${LANG_ENGLISH} "Uninstall Winc Peek"
LangString UninstallLink ${LANG_SIMPCHINESE} "卸载 Winc Peek"

Section "Main"
  ; Stop existing processes if running so files can be overwritten cleanly.
  nsExec::ExecToStack 'taskkill /F /IM winc-peek.exe'
  Pop $0
  Pop $1
  nsExec::ExecToStack 'taskkill /F /IM WincPeek.Settings.exe'
  Pop $0
  Pop $1
  nsExec::ExecToStack `powershell -NoProfile -Command "Get-Process -Name winc -ErrorAction SilentlyContinue | Where-Object { $$_.Path -eq '$INSTDIR\winc.exe' } | Stop-Process -Force"`
  Pop $0
  Pop $1
  Sleep 300

  SetOutPath "$INSTDIR"
  File /r "${STAGE_DIR}\*.*"

  ; Start Menu shortcuts
  CreateDirectory "$SMPROGRAMS\Winc Peek"
  CreateShortcut "$SMPROGRAMS\Winc Peek\Winc Peek.lnk" "$INSTDIR\winc-peek.exe" "" "$INSTDIR\winc-peek.exe" 0
  CreateShortcut "$SMPROGRAMS\Winc Peek\$(UninstallLink).lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0

  ; App Paths entry
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\winc-peek.exe" "" "$INSTDIR\winc-peek.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\winc-peek.exe" "Path" "$INSTDIR"

  ; Add/Remove Programs uninstaller registration
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek" "DisplayName" "Winc Peek"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek" "Publisher" "booyuan"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek" "DisplayIcon" "$INSTDIR\winc-peek.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::ExecToStack 'taskkill /F /IM winc-peek.exe'
  Pop $0
  Pop $1
  nsExec::ExecToStack 'taskkill /F /IM WincPeek.Settings.exe'
  Pop $0
  Pop $1
  nsExec::ExecToStack `powershell -NoProfile -Command "Get-Process -Name winc -ErrorAction SilentlyContinue | Where-Object { $$_.Path -eq '$INSTDIR\winc.exe' } | Stop-Process -Force"`
  Pop $0
  Pop $1
  Sleep 300

  Delete "$SMPROGRAMS\Winc Peek\Winc Peek.lnk"
  Delete "$SMPROGRAMS\Winc Peek\$(UninstallLink).lnk"
  RMDir "$SMPROGRAMS\Winc Peek"

  Delete "$APPDATA\Microsoft\Windows\Start Menu\Programs\Winc Peek.lnk"

  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WincPeek"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\winc-peek.exe"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek"

  RMDir /r "$INSTDIR"
SectionEnd
