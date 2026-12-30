Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"
!include "FileFunc.nsh"
!include "WordFunc.nsh"

!define APP_NAME "Athilia Launcher"
!define APP_ID "AthiliaLauncher"
!define APP_VERSION "0.1.2-beta"
!define APP_PUBLISHER "Athilia"
!define APP_URL "https://athilia.fun"
!define APP_EXE "AthiliaLauncher.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_ID}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define APP_REG_KEY "Software\Athilia\${APP_ID}"
!ifndef PACKAGING
  !define PACKAGING "${__FILEDIR__}"
!endif
!define SOURCE_DIR "${PACKAGING}\..\.build\dist-win\AthiliaLauncher"
!define OUT_FILE "${PACKAGING}\..\.build\installers\Athilia-Launcher-Setup-${APP_VERSION}.exe"

Name "${APP_NAME}"
OutFile "${OUT_FILE}"
InstallDir "$PROGRAMFILES64\${APP_ID}"
InstallDirRegKey HKLM "${APP_REG_KEY}" "InstallLocation"
RequestExecutionLevel admin
BrandingText "Athilia · северный сервер"
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "0.1.2.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "FileDescription" "Athilia Launcher — установщик"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "LegalCopyright" "Athilia"

!define MUI_ICON "${PACKAGING}\assets\icon.ico"
!define MUI_UNICON "${PACKAGING}\assets\icon.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "${PACKAGING}\assets\header.bmp"
!define MUI_HEADERIMAGE_RIGHT
!define MUI_WELCOMEFINISHPAGE_BITMAP "${PACKAGING}\assets\wizard.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${PACKAGING}\assets\wizard.bmp"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Установка Athilia Launcher"
!define MUI_WELCOMEPAGE_TEXT "Мастер установит Athilia Launcher ${APP_VERSION}. Если лаунчер уже установлен, мастер обновит его и сохранит настройки, аккаунты и миры.$\r$\n$\r$\nНажмите «Далее», чтобы продолжить."
!define MUI_DIRECTORYPAGE_TEXT_TOP "Папка установки Athilia Launcher. Если лаунчер уже установлен, файлы будут обновлены, а настройки и данные сохранятся."
!define MUI_FINISHPAGE_TITLE "Athilia Launcher готов к работе"
!define MUI_FINISHPAGE_TEXT "Лаунчер установлен. Откройте Athilia Launcher через меню «Пуск»."
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchAthilia
!define MUI_FINISHPAGE_RUN_TEXT "Запустить Athilia Launcher"
!define MUI_FINISHPAGE_NOREBOOTSUPPORT
!define MUI_FINISHPAGE_NOAUTOCLOSE

Var RestartAfterInstall
Var IsUpdate
Var WantDesktop
Var OptionsDialog
Var DesktopCheckbox
Var InfoLabel

!insertmacro MUI_PAGE_WELCOME

Page custom OptionsPage OptionsPageLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Russian"

Function LaunchAthilia
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${APP_EXE}"'
FunctionEnd

Function .onInit
  SetRegView 64
  SetShellVarContext all
  StrCpy $RestartAfterInstall "0"
  ${If} $EXEFILE == "athilia-update.exe"
    IfSilent +2
    MessageBox MB_OK|MB_ICONINFORMATION "Перед установкой полностью закройте старый лаунчер. Если крестик только скрывает окно, завершите Athilia Launcher через диспетчер задач."
  ${EndIf}
  ReadRegStr $0 HKLM "${APP_REG_KEY}" "Version"
  ${If} $0 != ""
    ${VersionCompare} "$0" "${APP_VERSION}" $1
    ${If} $1 == 1
      MessageBox MB_ICONSTOP "Уже установлена более новая версия Athilia." /SD IDOK
      SetErrorLevel 2
      Abort
    ${EndIf}
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $RestartAfterInstall "1"
    ClearErrors
    ${GetOptions} $0 "/WAITPID=" $1
    ${IfNot} ${Errors}
      System::Call 'kernel32::OpenProcess(i 0x00100000, i 0, i r1) p.r2'
      ${If} $2 != 0
        System::Call 'kernel32::WaitForSingleObject(p r2, i 30000) i.r3'
        System::Call 'kernel32::CloseHandle(p r2)'
        ${If} $3 != 0
          MessageBox MB_ICONSTOP "Закройте Athilia Launcher и повторите обновление."
          SetErrorLevel 3
          Abort
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
  StrCpy $IsUpdate "0"
  StrCpy $WantDesktop "1"
  ReadRegStr $0 HKLM "${UNINST_KEY}" "InstallLocation"
  ${If} $0 != ""
    StrCpy $INSTDIR $0
    StrCpy $IsUpdate "1"
  ${Else}
    ReadRegStr $0 HKLM "${APP_REG_KEY}" "InstallLocation"
    ${If} $0 != ""
      StrCpy $INSTDIR $0
      StrCpy $IsUpdate "1"
    ${Else}
      ${If} ${FileExists} "$PROGRAMFILES64\${APP_ID}\${APP_EXE}"
        StrCpy $INSTDIR "$PROGRAMFILES64\${APP_ID}"
        StrCpy $IsUpdate "1"
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ${If} $IsUpdate == "1"
    ${IfNot} ${FileExists} "$DESKTOP\Athilia Launcher.lnk"
      StrCpy $WantDesktop "0"
    ${EndIf}
  ${EndIf}
FunctionEnd

Function OptionsPage
  nsDialogs::Create 1018
  Pop $OptionsDialog
  ${If} $OptionsDialog == error
    Abort
  ${EndIf}

  ${If} $IsUpdate == "1"
    ${NSD_CreateLabel} 0 0 100% 26u "Лаунчер уже установлен — файлы будут обновлены, данные и настройки сохранятся."
    Pop $InfoLabel
  ${Else}
    ${NSD_CreateLabel} 0 0 100% 26u "Ярлык Athilia Launcher появится в меню «Пуск»."
    Pop $InfoLabel
  ${EndIf}

  ${NSD_CreateCheckbox} 0 36u 100% 12u "Создать ярлык на рабочем столе"
  Pop $DesktopCheckbox
  ${If} $WantDesktop == 1
    ${NSD_SetState} $DesktopCheckbox ${BST_CHECKED}
  ${EndIf}


  nsDialogs::Show
FunctionEnd

Function OptionsPageLeave
  ${NSD_GetState} $DesktopCheckbox $WantDesktop
  ${If} $WantDesktop == ${BST_CHECKED}
    StrCpy $WantDesktop "1"
  ${Else}
    StrCpy $WantDesktop "0"
  ${EndIf}
FunctionEnd

Section "Athilia Launcher" SecMain
  SectionIn RO

  SetOutPath "$INSTDIR"
  ${If} ${FileExists} "$INSTDIR\${APP_EXE}"
    checklock:
    ClearErrors
    FileOpen $0 "$INSTDIR\${APP_EXE}" a
    ${If} ${Errors}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Закройте Athilia Launcher через трей и нажмите «Повторить»." IDRETRY checklock
      SetErrorLevel 4
      Abort
    ${EndIf}
    FileClose $0
  ${EndIf}
  File "${SOURCE_DIR}\${APP_EXE}"
  !if /FileExists "${SOURCE_DIR}\WebView2Loader.dll"
    File "${SOURCE_DIR}\WebView2Loader.dll"
  !endif

  CreateDirectory "$SMPROGRAMS\Athilia Launcher"
  CreateShortcut "$SMPROGRAMS\Athilia Launcher\Athilia Launcher.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Athilia Launcher\Удалить Athilia Launcher.lnk" "$INSTDIR\Uninstall.exe"

  ${If} $WantDesktop == "1"
    CreateShortcut "$DESKTOP\Athilia Launcher.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  ${Else}
    ${If} $IsUpdate != "1"
      Delete "$DESKTOP\Athilia Launcher.lnk"
    ${EndIf}
  ${EndIf}

  ${If} $IsUpdate == "1"
    DeleteRegValue HKCU "${RUN_KEY}" "${APP_ID}"
    DeleteRegValue HKCU "${RUN_KEY}" "Athilia"
  ${EndIf}

  WriteRegStr HKLM "${APP_REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${APP_REG_KEY}" "Version" "${APP_VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}" "" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}" "Path" "$INSTDIR"

  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegStr HKLM "${UNINST_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKLM "${UNINST_KEY}" "EstimatedSize" "$0"
  ${If} $RestartAfterInstall == "1"
    ; Start via the desktop shell instead of inheriting the elevated installer token.
    Call LaunchAthilia
  ${EndIf}
SectionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
  IfSilent unConfirm
  MessageBox MB_YESNO "Удалить ${APP_NAME} с этого компьютера?" IDYES unConfirm
  Abort
  unConfirm:
FunctionEnd

Section "Uninstall"
  Delete "$DESKTOP\Athilia Launcher.lnk"
  Delete "$SMPROGRAMS\Athilia Launcher\Athilia Launcher.lnk"
  Delete "$SMPROGRAMS\Athilia Launcher\Удалить Athilia Launcher.lnk"
  RMDir "$SMPROGRAMS\Athilia Launcher"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\WebView2Loader.dll"
  RMDir "$INSTDIR"
  DeleteRegValue HKCU "${RUN_KEY}" "${APP_ID}"
  DeleteRegKey HKLM "${APP_REG_KEY}"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}"
  DeleteRegKey HKLM "${UNINST_KEY}"
SectionEnd
