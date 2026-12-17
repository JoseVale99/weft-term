Unicode true
Name "Weft"
OutFile "..\ui\iced\target\Weft_${VERSION}_x64-setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Weft Native"
Icon "..\ui\iced\icons-app\icon.ico"
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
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
