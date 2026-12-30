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
!define MUI_WELCOMEPAGE_TEXT "Lunavo будет установлен для текущего пользователя Windows.$\r$\n$\r$\nПрава администратора не нужны. При обновлении закройте Lunavo. Ваши настройки и сохранённые данные не удаляются.$\r$\n$\r$\nНажмите «Далее», чтобы продолжить."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

; Fail before modifying application files if a previous instance is using them.
!macro CheckUnlocked PATH
  ${If} ${FileExists} "${PATH}"
    System::Call 'kernel32::CreateFileW(w "${PATH}", i 0x40000000, i 0, p 0, i 3, i 0x80, p 0) p.r0'
    ${If} $0 = -1
      MessageBox MB_OK|MB_ICONEXCLAMATION "Закройте Lunavo и повторите операцию. Не удалось получить доступ к файлу." /SD IDOK
      SetErrorLevel 2
      Abort
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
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

Section /o "Ярлык на рабочем столе" DesktopLink
  SetOutPath "$INSTDIR"
  CreateShortcut "$DESKTOP\Lunavo.lnk" "$INSTDIR\lunavo.exe" "" "$INSTDIR\lunavo.exe"
  WriteRegDWORD HKCU "${ARP}" "DesktopShortcut" 1
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${Core} "Приложение Lunavo, необходимые библиотеки и лицензии."
  !insertmacro MUI_DESCRIPTION_TEXT ${DesktopLink} "Добавляет ярлык Lunavo на рабочий стол."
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
