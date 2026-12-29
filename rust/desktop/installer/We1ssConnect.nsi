; The Windows installer. The names below are those of every earlier version, so a new one
; replaces it in place: same folder, same entry in "Installed apps".
;
; makensis -DVERSION=1.14.2 -DFILES=<folder> -DOUT=<setup.exe> We1ssConnect.nsi
; FILES holds We1ssConnect.exe, we1ssconnect-core.exe, wintun.dll and MicrosoftEdgeWebview2Setup.exe.
Unicode true
SetCompressor /SOLID lzma

!define COMPANY "WeIbSchatten"
!define PRODUCT "We1ssConnect"
!define PROGRAM "We1ssConnect.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\WeIbSchattenWe1ssConnect"
!define WEBVIEW_KEY "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

!include "FileFunc.nsh"
!include "MUI2.nsh"
!include "WinVer.nsh"
!include "x64.nsh"

Name "${PRODUCT}"
OutFile "${OUT}"
InstallDir "$PROGRAMFILES64\${COMPANY}\${PRODUCT}"
; It asks for administrator rights itself (Elevate): versions up to 1.11.5 start it in a way that
; Windows refuses for a program that demands them in its manifest.
RequestExecutionLevel user
ManifestDPIAware true
ShowInstDetails show

VIProductVersion "${VERSION}.0"
VIFileVersion "${VERSION}.0"
VIAddVersionKey "CompanyName" "${COMPANY}"
VIAddVersionKey "FileDescription" "${PRODUCT} Installer"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "© ${COMPANY}"
VIAddVersionKey "ProductName" "${PRODUCT}"

!define MUI_ICON "..\icons\icon.ico"
!define MUI_UNICON "..\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_NOAUTOCLOSE

; Versions 1.14.0 to 1.14.4 start it hidden, and Windows keeps to that until the window is shown again.
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ShowInstaller
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function ShowInstaller
  ShowWindow $HWNDPARENT ${SW_SHOW}
  BringToFront
FunctionEnd

; Starts PROGRAM again as administrator, unless this process already is one.
!macro Elevate PROGRAM
  UserInfo::GetAccountType
  Pop $0
  ${If} $0 != "Admin"
    ${GetParameters} $1
    ClearErrors
    ${GetOptions} $1 "/elevated" $2
    ${If} ${Errors}
      ClearErrors
      ExecShell "runas" "${PROGRAM}" "/elevated $1" SW_SHOWNORMAL
      ${IfNot} ${Errors}
        Quit
      ${EndIf}
    ${EndIf}
    MessageBox MB_OK|MB_ICONEXCLAMATION "We1ssConnect Setup needs administrator rights. Nothing was changed." /SD IDOK
    SetErrorLevel 740
    Quit
  ${EndIf}
!macroend

Function un.onInit
  ; This runs in a copy in the temporary folder.
  !insertmacro Elevate "$INSTDIR\uninstall.exe"
FunctionEnd

Function .onInit
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK "We1ssConnect needs Windows 10 or later." /SD IDOK
    SetErrorLevel 64
    Quit
  ${EndIf}
  ${IfNot} ${IsNativeAMD64}
    MessageBox MB_OK "We1ssConnect needs 64-bit Windows (x64)." /SD IDOK
    SetErrorLevel 65
    Quit
  ${EndIf}
  !insertmacro Elevate "$EXEPATH"
FunctionEnd

Section
  SetShellVarContext all
  SetRegView 64

  ReadRegStr $0 HKLM "${WEBVIEW_KEY}" "pv"
  ${If} $0 == ""
    DetailPrint "Installing: WebView2 Runtime"
    InitPluginsDir
    File "/oname=$PLUGINSDIR\webview2.exe" "${FILES}\MicrosoftEdgeWebview2Setup.exe"
    ExecWait '"$PLUGINSDIR\webview2.exe" /silent /install'
  ${EndIf}

  SetOutPath $INSTDIR
  File "${FILES}\${PROGRAM}"
  File "${FILES}\we1ssconnect-core.exe"
  ; VPN mode: Xray loads the Wintun driver library from next to its program.
  File "${FILES}\wintun.dll"

  CreateShortcut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\${PROGRAM}"
  CreateShortcut "$DESKTOP\${PRODUCT}.lnk" "$INSTDIR\${PROGRAM}"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "${COMPANY}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${PROGRAM}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegStr HKLM "${UNINSTALL_KEY}" "QuietUninstallString" "$\"$INSTDIR\uninstall.exe$\" /S"
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "uninstall"
  SetShellVarContext all
  SetRegView 64
  ; Only what the installer put there: the folder may be one the user picked.
  Delete "$INSTDIR\${PROGRAM}"
  Delete "$INSTDIR\we1ssconnect-core.exe"
  Delete "$INSTDIR\wintun.dll"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${PRODUCT}.lnk"
  Delete "$DESKTOP\${PRODUCT}.lnk"
  DeleteRegKey HKLM "${UNINSTALL_KEY}"

  ; The window's browser data, of this version and of the ones before 1.13. Settings stay.
  SetShellVarContext current
  RMDir /r "$LOCALAPPDATA\com.we1bschatten.we1ssconnect"
  RMDir /r "$APPDATA\We1ssConnect.exe"
SectionEnd
