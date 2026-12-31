; Instalátor je tichý: vzhled obstará sám updater spuštěný s --install, tenhle skript jen kopíruje soubory.
Unicode true
!include LogicLib.nsh
!include FileFunc.nsh
!ifndef NAZEV ; jiné jméno jen pro zkoušení vedle nainstalované verze
  !define NAZEV "Draci a pohoda"
!endif
!define EXE "draci-a-pohoda-updater.exe"
!define KLIC "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAZEV}"
!define WEBVIEW "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "${NAZEV}"
OutFile "${NAZEV} - instalace.exe"
Icon "src-tauri\icons\icon.ico"
UninstallIcon "src-tauri\icons\icon.ico"
InstallDir "$LOCALAPPDATA\${NAZEV}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
SilentInstall silent
SilentUnInstall silent
LoadLanguageFile "${NSISDIR}\Contrib\Language files\Czech.nlf"
VIProductVersion "${VERZE}.0"
VIAddVersionKey /LANG=${LANG_CZECH} "ProductName" "${NAZEV}"
VIAddVersionKey /LANG=${LANG_CZECH} "FileDescription" "Instalace updateru ${NAZEV}"
VIAddVersionKey /LANG=${LANG_CZECH} "FileVersion" "${VERZE}"
VIAddVersionKey /LANG=${LANG_CZECH} "LegalCopyright" "samik5head"

Section
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/PROVED" $R1
  ${IfNot} ${Errors}
    Call Nainstaluj
    Return
  ${EndIf}

  ; Okno potřebuje WebView2, ve Windows 11 je vždy, ve starších skoro vždy.
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW}" "pv"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "Software\${WEBVIEW}" "pv"
  ${EndIf}
  ${If} $0 == ""
    MessageBox MB_OKCANCEL|MB_ICONINFORMATION "Chybí ti součást Windows jménem WebView2, bez ní se okno neukáže.$\n$\nMám ji stáhnout od Microsoftu? Chvilku to potrvá." IDOK +2
    Abort
    InitPluginsDir
    nsExec::Exec '"$SYSDIR\curl.exe" -fsSL -o "$PLUGINSDIR\webview2.exe" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"'
    Pop $0
    ${If} $0 == 0
      ExecWait '"$PLUGINSDIR\webview2.exe" /silent /install' $0
    ${EndIf}
    ${If} $0 != 0
      MessageBox MB_ICONSTOP "WebView2 se nepodařilo nainstalovat. Zkontroluj internet a spusť instalaci znovu."
      Abort
    ${EndIf}
  ${EndIf}

  InitPluginsDir
  SetOutPath $PLUGINSDIR
  File "src-tauri\target\release\${EXE}"
  ExecWait '"$PLUGINSDIR\${EXE}" --install "$EXEPATH" "$INSTDIR"'
  SetOutPath $TEMP
SectionEnd

Function Nainstaluj
  SetOutPath $INSTDIR
  ClearErrors
  SetOverwrite try
  File "src-tauri\target\release\${EXE}"
  ${If} ${Errors}
    SetErrorLevel 2
    Return
  ${EndIf}
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAZEV}.lnk" "$INSTDIR\${EXE}"
  ClearErrors
  ${GetOptions} $R0 "/PLOCHA" $R1
  ${IfNot} ${Errors}
    CreateShortcut "$DESKTOP\${NAZEV}.lnk" "$INSTDIR\${EXE}"
  ${EndIf}
  WriteRegStr HKCU "${KLIC}" "DisplayName" "${NAZEV}"
  WriteRegStr HKCU "${KLIC}" "DisplayVersion" "${VERZE}"
  WriteRegStr HKCU "${KLIC}" "Publisher" "samik5head"
  WriteRegStr HKCU "${KLIC}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${KLIC}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KLIC}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KLIC}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /TISE'
  WriteRegDWORD HKCU "${KLIC}" "EstimatedSize" 3700
  WriteRegDWORD HKCU "${KLIC}" "NoModify" 1
  WriteRegDWORD HKCU "${KLIC}" "NoRepair" 1
  SetErrorLevel 0
FunctionEnd

Section Uninstall
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/TISE" $R1
  ${If} ${Errors}
    MessageBox MB_YESNO|MB_ICONQUESTION "Odinstalovat updater ${NAZEV}?$\n$\nModpack, mody i tvoje světy zůstanou na místě." IDYES +2
    Abort
  ${EndIf}
  ClearErrors
  Delete "$INSTDIR\${EXE}"
  ${If} ${Errors}
    MessageBox MB_ICONEXCLAMATION "Updater je ještě spuštěný. Zavři ho a zkus to znovu."
    Abort
  ${EndIf}
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAZEV}.lnk"
  Delete "$DESKTOP\${NAZEV}.lnk"
  DeleteRegKey HKCU "${KLIC}"
SectionEnd
