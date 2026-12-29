; Winc Peek NSIS Installer Script (per-user, no UAC required)
Unicode True
!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "LogicLib.nsh"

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

Var OptDialog
Var ChkShortcut
Var ChkTray
Var ChkAutoStart
Var OptShortcut
Var OptTray
Var OptAutoStart
Var CfgLine
Var CfgFound
Var CfgVal
Var CfgIn
Var CfgOut

!define MUI_ICON "..\assets\winc-peek.ico"
!define MUI_UNICON "..\assets\winc-peek.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\winc-peek.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(LaunchWincPeek)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
Page custom OptionsPageCreate OptionsPageLeave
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
LangString OptionsTitle ${LANG_ENGLISH} "Installation Options"
LangString OptionsTitle ${LANG_SIMPCHINESE} "安装选项"
LangString OptionsSubtitle ${LANG_ENGLISH} "Choose shortcuts and startup preferences."
LangString OptionsSubtitle ${LANG_SIMPCHINESE} "选择需要创建的快捷方式与启动偏好。"
LangString OptShortcutText ${LANG_ENGLISH} "Create Start Menu and Desktop shortcuts"
LangString OptShortcutText ${LANG_SIMPCHINESE} "创建开始菜单和桌面快捷方式"
LangString OptTrayText ${LANG_ENGLISH} "Show system tray icon"
LangString OptTrayText ${LANG_SIMPCHINESE} "显示系统托盘图标"
LangString OptAutoStartText ${LANG_ENGLISH} "Start with Windows"
LangString OptAutoStartText ${LANG_SIMPCHINESE} "开机自动启动"

Function .onInit
  StrCpy $OptShortcut ${BST_CHECKED}
  StrCpy $OptTray ${BST_CHECKED}
  StrCpy $OptAutoStart ${BST_UNCHECKED}
FunctionEnd

Function OptionsPageCreate
  !insertmacro MUI_HEADER_TEXT "$(OptionsTitle)" "$(OptionsSubtitle)"
  nsDialogs::Create 1018
  Pop $OptDialog
  ${If} $OptDialog == error
    Abort
  ${EndIf}

  ${NSD_CreateCheckbox} 0 12u 100% 14u "$(OptShortcutText)"
  Pop $ChkShortcut
  ${NSD_SetState} $ChkShortcut $OptShortcut

  ${NSD_CreateCheckbox} 0 34u 100% 14u "$(OptTrayText)"
  Pop $ChkTray
  ${NSD_SetState} $ChkTray $OptTray

  ${NSD_CreateCheckbox} 0 56u 100% 14u "$(OptAutoStartText)"
  Pop $ChkAutoStart
  ${NSD_SetState} $ChkAutoStart $OptAutoStart

  nsDialogs::Show
FunctionEnd

Function OptionsPageLeave
  ${NSD_GetState} $ChkShortcut $OptShortcut
  ${NSD_GetState} $ChkTray $OptTray
  ${NSD_GetState} $ChkAutoStart $OptAutoStart
FunctionEnd

; Writes or updates show_tray_icon=<true|false> in $APPDATA\WincPeek\config.ini using pure NSIS I/O.
Function WriteTraySetting
  ${If} $OptTray == ${BST_CHECKED}
    StrCpy $CfgVal "true"
  ${Else}
    StrCpy $CfgVal "false"
  ${EndIf}

  CreateDirectory "$APPDATA\WincPeek"
  ${IfNot} ${FileExists} "$APPDATA\WincPeek\config.ini"
    FileOpen $CfgOut "$APPDATA\WincPeek\config.ini" w
    FileWrite $CfgOut "# Winc Peek configuration$\n"
    FileWrite $CfgOut "show_tray_icon=$CfgVal$\n"
    FileClose $CfgOut
    Return
  ${EndIf}

  StrCpy $CfgFound "0"
  FileOpen $CfgIn "$APPDATA\WincPeek\config.ini" r
  FileOpen $CfgOut "$APPDATA\WincPeek\config.ini.tmp" w
  ${Do}
    FileRead $CfgIn $CfgLine
    ${If} $CfgLine == ""
      ${ExitDo}
    ${EndIf}
    StrCpy $0 $CfgLine 15
    ${If} $0 == "show_tray_icon="
      FileWrite $CfgOut "show_tray_icon=$CfgVal$\n"
      StrCpy $CfgFound "1"
    ${Else}
      FileWrite $CfgOut "$CfgLine"
    ${EndIf}
  ${Loop}
  ${If} $CfgFound == "0"
    FileWrite $CfgOut "show_tray_icon=$CfgVal$\n"
  ${EndIf}
  FileClose $CfgIn
  FileClose $CfgOut
  Delete "$APPDATA\WincPeek\config.ini"
  Rename "$APPDATA\WincPeek\config.ini.tmp" "$APPDATA\WincPeek\config.ini"
FunctionEnd

Section "Main"
  ; Stop existing process if running so files can be overwritten cleanly.
  nsExec::ExecToStack 'taskkill /F /IM winc-peek.exe'
  Pop $0
  Pop $1
  Sleep 300

  SetOutPath "$INSTDIR"
  File /r "${STAGE_DIR}\*.*"

  ; Apply tray icon preference into config.ini
  Call WriteTraySetting

  ; Optional Start Menu and Desktop shortcuts
  ${If} $OptShortcut == ${BST_CHECKED}
    CreateDirectory "$SMPROGRAMS\Winc Peek"
    CreateShortcut "$SMPROGRAMS\Winc Peek\Winc Peek.lnk" "$INSTDIR\winc-peek.exe" "" "$INSTDIR\winc-peek.exe" 0
    CreateShortcut "$SMPROGRAMS\Winc Peek\$(UninstallLink).lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0
    CreateShortcut "$DESKTOP\Winc Peek.lnk" "$INSTDIR\winc-peek.exe" "" "$INSTDIR\winc-peek.exe" 0
  ${EndIf}

  ; Optional auto-start on Windows sign-in
  ${If} $OptAutoStart == ${BST_CHECKED}
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WincPeek" '"$INSTDIR\winc-peek.exe"'
  ${Else}
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WincPeek"
  ${EndIf}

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
  Sleep 300

  Delete "$DESKTOP\Winc Peek.lnk"
  Delete "$SMPROGRAMS\Winc Peek\Winc Peek.lnk"
  Delete "$SMPROGRAMS\Winc Peek\$(UninstallLink).lnk"
  RMDir "$SMPROGRAMS\Winc Peek"

  Delete "$APPDATA\Microsoft\Windows\Start Menu\Programs\Winc Peek.lnk"

  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WincPeek"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\App Paths\winc-peek.exe"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WincPeek"

  RMDir /r "$INSTDIR"
SectionEnd
