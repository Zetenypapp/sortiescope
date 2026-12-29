; The installer itself: files, shortcuts, uninstall entry. Works silently (/S /D=folder), the window
; around it is setup\src\main.rs. Only for this user, so Windows never asks for an administrator.
; makensis /DVERSION=0.1.0 /DEXE=path\sortiescope.exe /DOUT=path\installer.exe installer.nsi
Unicode true
SetCompressor /SOLID lzma
Name "Sortiescope"
OutFile "${OUT}"
Icon "..\assets\sortiescope.ico"
UninstallIcon "..\assets\sortiescope.ico"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Sortiescope"
InstallDirRegKey HKCU "Software\Sortiescope" "Folder"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Sortiescope"
VIAddVersionKey "FileDescription" "Sortiescope installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" ""
!include FileFunc.nsh
!define ENTRY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sortiescope"
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

; A program that runs can't be written to. Never closed for the user: it may be recording.
!macro free
  IfFileExists "$INSTDIR\sortiescope.exe" 0 free
  ClearErrors
  FileOpen $0 "$INSTDIR\sortiescope.exe" a
  IfErrors 0 closed
    IfSilent +2
    MessageBox MB_ICONEXCLAMATION "Sortiescope is open. Close it and try again."
    SetErrorLevel 3
    Quit
  closed:
  FileClose $0
  free:
!macroend

Section
  !insertmacro free
  SetOutPath "$INSTDIR"
  ClearErrors
  File "/oname=sortiescope.exe" "${EXE}"
  File "..\LICENSE"
  File "..\THIRD-PARTY.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  IfErrors 0 +3
    SetErrorLevel 4
    Quit
  CreateShortcut "$SMPROGRAMS\Sortiescope.lnk" "$INSTDIR\sortiescope.exe"
  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "/NS" $2
  IfErrors 0 +2
    CreateShortcut "$DESKTOP\Sortiescope.lnk" "$INSTDIR\sortiescope.exe"
  WriteRegStr HKCU "Software\Sortiescope" "Folder" "$INSTDIR"
  WriteRegStr HKCU "${ENTRY}" "DisplayName" "Sortiescope"
  WriteRegStr HKCU "${ENTRY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${ENTRY}" "Publisher" "Zetenypapp"
  WriteRegStr HKCU "${ENTRY}" "DisplayIcon" "$INSTDIR\sortiescope.exe"
  WriteRegStr HKCU "${ENTRY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ENTRY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${ENTRY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${ENTRY}" "NoModify" 1
  WriteRegDWORD HKCU "${ENTRY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${ENTRY}" "EstimatedSize" $0
SectionEnd

; Recordings and settings stay: they are the user's.
Section "Uninstall"
  !insertmacro free
  ExecWait '"$INSTDIR\sortiescope.exe" --remove-from-dcs'
  Delete "$INSTDIR\sortiescope.exe"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Sortiescope.lnk"
  Delete "$DESKTOP\Sortiescope.lnk"
  DeleteRegKey HKCU "${ENTRY}"
  DeleteRegKey HKCU "Software\Sortiescope"
SectionEnd
