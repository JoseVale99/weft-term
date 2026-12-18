Unicode true
Name "Weft"
OutFile "..\ui\iced\target\Weft_${VERSION}_x64-setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Weft Native"
!include "MUI2.nsh"
!define MUI_ICON "..\ui\iced\icons-app\icon.ico"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\weft-iced.exe"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(DesktopShortcut)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateDesktopShortcut
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"

LangString DesktopShortcut ${LANG_ENGLISH} "Create a desktop shortcut"
LangString DesktopShortcut ${LANG_SPANISH} "Crear un acceso directo en el escritorio"

Function CreateDesktopShortcut
  CreateShortcut "$DESKTOP\Weft Native.lnk" "$INSTDIR\weft-iced.exe"
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File "..\ui\iced\target\release\weft-iced.exe"
  File "..\LICENSE"
  File "..\README.md"
  File "..\ui\iced\vendor\cosmic-text\LICENSE-*"
  File "..\ui\iced\support\heritage-themes-license.txt"
  File /oname=lucide.txt "..\ui\iced\icons\LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Weft Native.lnk" "$INSTDIR\weft-iced.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WeftNative" "DisplayName" "Weft Native"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WeftNative" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WeftNative" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd
Section "Uninstall"
  Delete "$DESKTOP\Weft Native.lnk"
  Delete "$SMPROGRAMS\Weft Native.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WeftNative"
  Delete "$INSTDIR\weft-iced.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\LICENSE-MIT"
  Delete "$INSTDIR\LICENSE-APACHE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\heritage-themes-license.txt"
  Delete "$INSTDIR\lucide.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
