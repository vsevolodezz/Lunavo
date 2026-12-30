Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID zlib
CRCCheck force

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!define APP "Lunavo"
!ifndef VERSION
!error "Pass the desktop Cargo version using /DVERSION or -DVERSION"
!endif
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\Lunavo"
Name "${APP}"
OutFile "..\Lunavo-${VERSION}-x64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Lunavo"
Icon "lunavo.ico"
UninstallIcon "lunavo.ico"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1049 "ProductName" "Lunavo"
VIAddVersionKey /LANG=1049 "FileDescription" "Lunavo Windows x64 Setup"
VIAddVersionKey /LANG=1049 "FileVersion" "${VERSION}.0"
VIAddVersionKey /LANG=1049 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1049 "CompanyName" "Lunavo"
VIAddVersionKey /LANG=1049 "LegalCopyright" "Lunavo contributors"
VIAddVersionKey /LANG=1033 "ProductName" "Lunavo"
VIAddVersionKey /LANG=1033 "FileDescription" "Lunavo Windows x64 Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "CompanyName" "Lunavo"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Lunavo contributors"
BrandingText "Lunavo"

!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Установка Lunavo"
!define MUI_WELCOMEPAGE_TEXT "Lunavo будет установлен для текущего пользователя Windows.$\r$\n$\r$\nПрава администратора не нужны. При обновлении установщик закроет запущенную копию Lunavo из папки установки. Ваши настройки и сохранённые данные не удаляются.$\r$\n$\r$\nНажмите «Далее», чтобы продолжить."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\lunavo.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Запустить Lunavo"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchLunavo
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

; Eframe's root HWND keeps this title even when it is hidden in the tray.
; Register the particular process (PID + creation time), NOT a filename: the
; Restart Manager must not close portable copies or unrelated file holders.
Function CloseInstalledLunavo
  IfFileExists "$INSTDIR\lunavo.exe" 0 done
  System::Call 'rstrtmgr::RmStartSession(*i .R0, i 0, w .r0) i.r1'
  StrCmp $1 0 0 done
  StrCpy $R1 0
  StrCpy $0 0
  ${Do}
    FindWindow $0 "" "Lunavo" 0 $0
    ${If} $0 = 0
      ${ExitDo}
    ${EndIf}
    System::Call 'user32::GetWindowThreadProcessId(p r0, *i .r1)'
    System::Call 'kernel32::OpenProcess(i 0x101000, i 0, i r1) p.r2'
    ${If} $2 != 0
      System::Call 'kernel32::QueryFullProcessImageNameW(p r2, i 0, w .r3, *i ${NSIS_MAX_STRLEN}) i.r4'
      ${If} $4 != 0
      ${AndIf} $3 == "$INSTDIR\lunavo.exe"
        ; The in-app updater already requested normal exit. Let it finish first.
        System::Call 'kernel32::WaitForSingleObject(p r2, i 750) i.r4'
        ${If} $4 = 258
          ; Newer clients interpret this particular close as tray «Выйти», so
          ; settings/session shutdown runs normally even when CloseToTray is on.
          System::Call 'user32::SetPropW(p r0, w "Lunavo.QuitForUpdate", p 1) i.r4'
          ${If} $4 != 0
            System::Call 'user32::IsWindowVisible(p r0) i.r4'
            ${If} $4 = 0
              System::Call 'user32::ShowWindowAsync(p r0, i 4)'
            ${EndIf}
            System::Call 'user32::PostMessageW(p r0, i 0x10, p 0, p 0) i.r4'
            ${If} $4 != 0
              System::Call 'kernel32::WaitForSingleObject(p r2, i 2500) i.r4'
            ${EndIf}
            ; If the thread is gone, never touch a potentially recycled HWND.
            System::Call 'kernel32::WaitForSingleObject(p r2, i 0) i.r4'
            ${If} $4 = 258
              System::Call 'user32::RemovePropW(p r0, w "Lunavo.QuitForUpdate")'
            ${EndIf}
          ${EndIf}
          System::Call 'kernel32::WaitForSingleObject(p r2, i 0) i.r4'
        ${EndIf}
        ${If} $4 = 258
          ; RM_UNIQUE_PROCESS: DWORD PID followed by FILETIME (two DWORDs).
          System::Call '*(i r1, i 0, i 0) p.r5'
          ${If} $5 != 0
            IntPtrOp $6 $5 + 4
            System::Call 'kernel32::GetProcessTimes(p r2, p r6, *l .r7, *l .r8, *l .r9) i.r4'
            ${If} $4 != 0
              System::Call 'rstrtmgr::RmRegisterResources(i R0, i 0, p 0, i 1, p r5, i 0, p 0) i.r4'
              ${If} $4 = 0
                StrCpy $R1 1
              ${EndIf}
            ${EndIf}
            System::Free $5
          ${EndIf}
        ${EndIf}
      ${EndIf}
      System::Call 'kernel32::CloseHandle(p r2)'
    ${EndIf}
  ${Loop}
  ${If} $R1 = 1
    DetailPrint "Завершение работы Lunavo…"
    ; Older clients may ignore the session-end request and hide on WM_CLOSE.
    System::Call 'rstrtmgr::RmShutdown(i R0, i 0, p 0) i.r4'
    ${If} $4 = 351 ; ERROR_FAIL_SHUTDOWN
      MessageBox MB_YESNO|MB_DEFBUTTON2|MB_ICONEXCLAMATION "Lunavo не закрылся. Принудительно завершить приложение и продолжить? Несохранённое состояние может быть потеряно.$\r$\nЧтобы выйти самостоятельно через меню в трее, выберите «Нет»." /SD IDNO IDNO skip_force
      ; The session contains only the verified executable's PID + creation time.
      System::Call 'rstrtmgr::RmShutdown(i R0, i 1, p 0)'
skip_force:
    ${EndIf}
  ${EndIf}
  System::Call 'rstrtmgr::RmEndSession(i R0)'
done:
FunctionEnd

; A closing instance can have released its window but still hold either binary.
!macro CheckUnlocked PATH
  ${If} ${FileExists} "${PATH}"
    StrCpy $1 0
    ${Do}
      System::Call 'kernel32::CreateFileW(w "${PATH}", i 0x40000000, i 0, p 0, i 3, i 0x80, p 0) p.r0'
      ${If} $0 != -1
        System::Call 'kernel32::CloseHandle(p r0)'
        ${ExitDo}
      ${EndIf}
      IntOp $1 $1 + 1
      ${If} $1 >= 40
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Файл занят: ${PATH}.$\r$\nЕсли Lunavo ещё работает, выберите «Выйти» в трее и нажмите «Повторить»." /SD IDCANCEL IDRETRY +3
        SetErrorLevel 2
        Abort
        StrCpy $1 0
      ${EndIf}
      Sleep 125
    ${Loop}
  ${EndIf}
!macroend

Function .onInit
  ${IfNot} ${IsNativeAMD64}
    MessageBox MB_OK|MB_ICONSTOP "Этот установщик предназначен для Windows x64 (Intel/AMD)." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  SetShellVarContext current
  SetRegView 64
  ; Fixed per-user install location; never use an arbitrary command-line path.
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Lunavo"
  Call RestoreDesktopShortcutChoice
FunctionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
  ${If} $INSTDIR != "$LOCALAPPDATA\Programs\Lunavo"
    MessageBox MB_OK|MB_ICONSTOP "Не удалось подтвердить папку установки Lunavo." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
FunctionEnd

Section "Lunavo (обязательно)" Core
  SectionIn RO
  Call CloseInstalledLunavo
  !insertmacro CheckUnlocked "$INSTDIR\lunavo.exe"
  !insertmacro CheckUnlocked "$INSTDIR\libmpv-2.dll"
  ClearErrors
  SetOverwrite on
  SetOutPath "$INSTDIR"
  File "payload\lunavo.exe"
  File "payload\libmpv-2.dll"
  File "payload\README.md"
  File "payload\BUILD-AND-NOTICES.txt"
  File "payload\INSTALLER-NOTICES.txt"
  SetOutPath "$INSTDIR\licenses"
  File "payload\licenses\LICENSE-LunavoSymbols.txt"
  File "payload\licenses\mpv-Copyright.txt"
  File "payload\licenses\mpv-LICENSE.LGPL.txt"
  File "payload\licenses\mpv-LICENSE.GPL.txt"
  File "payload\licenses\nsis-Copyright.txt"
  SetOutPath "$INSTDIR\source"
  File "payload\source\Lunavo-Windows-${VERSION}.patch"
  File "LunavoInstaller.nsi"
  File "lunavo.ico"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "Не удалось записать все файлы Lunavo." /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\Lunavo"
  CreateShortcut "$SMPROGRAMS\Lunavo\Lunavo.lnk" "$INSTDIR\lunavo.exe" "" "$INSTDIR\lunavo.exe"
  WriteRegStr HKCU "${ARP}" "DisplayName" "Lunavo"
  WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${ARP}" "Publisher" "Lunavo"
  WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ARP}" "DisplayIcon" "$INSTDIR\lunavo.exe,0"
  WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${ARP}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${ARP}" "NoModify" 1
  WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
  WriteRegDWORD HKCU "${ARP}" "EstimatedSize" 155000
SectionEnd

Section "Ярлык на рабочем столе" DesktopLink
  SetOutPath "$INSTDIR"
  ; Keep an existing shortcut (including one made manually) as-is.
  ${IfNot} ${FileExists} "$DESKTOP\Lunavo.lnk"
    ClearErrors
    CreateShortcut "$DESKTOP\Lunavo.lnk" "$INSTDIR\lunavo.exe" "" "$INSTDIR\lunavo.exe"
    ${IfNot} ${Errors}
      WriteRegDWORD HKCU "${ARP}" "DesktopShortcut" 1
    ${EndIf}
    ClearErrors
  ${EndIf}
SectionEnd

Function RestoreDesktopShortcutChoice
  ; The new default is selected. Restore only an explicit previous opt-out.
  ClearErrors
  ReadRegDWORD $0 HKCU "${ARP}" "DesktopShortcutSelected"
  ${IfNot} ${Errors}
  ${AndIf} $0 = 0
    !insertmacro UnselectSection ${DesktopLink}
  ${EndIf}
  ClearErrors
FunctionEnd

Function .onInstSuccess
  ; Save the selected option independently of installer ownership of the link.
  ${If} ${SectionIsSelected} ${DesktopLink}
    WriteRegDWORD HKCU "${ARP}" "DesktopShortcutSelected" 1
  ${Else}
    WriteRegDWORD HKCU "${ARP}" "DesktopShortcutSelected" 0
  ${EndIf}
FunctionEnd

Function LaunchLunavo
  IfSilent done
  IfFileExists "$INSTDIR\lunavo.exe" 0 done
  SetOutPath "$INSTDIR"
  Exec '"$INSTDIR\lunavo.exe"'
done:
FunctionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${Core} "Приложение Lunavo, необходимые библиотеки и лицензии."
  !insertmacro MUI_DESCRIPTION_TEXT ${DesktopLink} "Создаёт ярлык Lunavo. Существующий ярлык сохраняется."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  !insertmacro CheckUnlocked "$INSTDIR\lunavo.exe"
  !insertmacro CheckUnlocked "$INSTDIR\libmpv-2.dll"
  ; Delete only files created by this installer. Do not remove any app data.
  Delete "$INSTDIR\lunavo.exe"
  Delete "$INSTDIR\libmpv-2.dll"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\BUILD-AND-NOTICES.txt"
  Delete "$INSTDIR\INSTALLER-NOTICES.txt"
  Delete "$INSTDIR\licenses\LICENSE-LunavoSymbols.txt"
  Delete "$INSTDIR\licenses\mpv-Copyright.txt"
  Delete "$INSTDIR\licenses\mpv-LICENSE.LGPL.txt"
  Delete "$INSTDIR\licenses\mpv-LICENSE.GPL.txt"
  Delete "$INSTDIR\licenses\nsis-Copyright.txt"
  Delete "$INSTDIR\source\Lunavo-Windows-${VERSION}.patch"
  Delete "$INSTDIR\source\LunavoInstaller.nsi"
  Delete "$INSTDIR\source\lunavo.ico"
  RMDir "$INSTDIR\licenses"
  RMDir "$INSTDIR\source"
  Delete "$SMPROGRAMS\Lunavo\Lunavo.lnk"
  RMDir "$SMPROGRAMS\Lunavo"
  ReadRegDWORD $0 HKCU "${ARP}" "DesktopShortcut"
  ${If} $0 == 1
    Delete "$DESKTOP\Lunavo.lnk"
  ${EndIf}
  DeleteRegKey HKCU "${ARP}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
