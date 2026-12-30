; The setup of "Why Is This So Loud?": for this person only, no administrator, one page. Made with `python installer/build.py`.
;   /S         silent: starts the app again only if it was running
;   /UPDATE    comes from the app itself: closes it, replaces it and starts it the way it was
;   /LANG=1045 another language than the one of Windows, by its number
;   /D=folder  another folder (has to be the last word)
; Removal: uninstall.exe [/S] [/DELETEDATA]
;
; What is delicate is done by the app: `--close` ends a running copy in a friendly way and waits for it, `--clean` gives every program
; its own volume back and takes the start entry away.
Unicode true
!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
!include nsDialogs.nsh
!include WinMessages.nsh

; Tests use other names and hand the test switch to the app.
!ifndef NAME
  !define NAME "Why Is This So Loud?"
!endif
!ifndef FOLDER
  !define FOLDER "Why Is This So Loud"
!endif
!ifndef ARGS
  !define ARGS ""
!endif
!define EXE "why-is-this-so-loud.exe"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${FOLDER}"

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${FOLDER}"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
ManifestSupportedOS all
BrandingText " "
ShowInstDetails nevershow
ShowUninstDetails nevershow
AutoCloseWindow true

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "Setup of ${NAME}"
VIAddVersionKey "CompanyName" "RafalOfficial"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 RafalOfficial. MIT license."
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_INSTFILESPAGE_FINISHHEADER_TEXT "$(done)"
!define MUI_INSTFILESPAGE_FINISHHEADER_SUBTEXT " "

Var Update
Var Ran
Var Data
Var Box

Page custom Hello
!insertmacro MUI_PAGE_INSTFILES
UninstPage custom un.Hello un.Bye
!insertmacro MUI_UNPAGE_INSTFILES
; Windows' own language if it's there, else English. The words are in words.txt.
!include "${WORDS}"

!macro Said UN
  Function ${UN}Icon
    ; The fox, big, on the left
    ${NSD_CreateIcon} 0 6u 32u 32u ""
    Pop $0
    System::Call 'kernel32::GetModuleHandle(p 0) p.r1'
    System::Call 'user32::LoadImage(p r1, p 103, i ${IMAGE_ICON}, i 64, i 64, i 0) p.r1'
    SendMessage $0 ${STM_SETIMAGE} ${IMAGE_ICON} $1
  FunctionEnd
!macroend
!insertmacro Said ""
!insertmacro Said "un."

!macro Language
  ClearErrors
  ${GetOptions} $R0 "/LANG=" $R1
  ${IfNot} ${Errors}
    StrCpy $LANGUAGE $R1
  ${EndIf}
!macroend

Function .onInit
  ${GetParameters} $R0
  !insertmacro Language
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $Update 1
  ${EndIf}
FunctionEnd

Function Hello
  !insertmacro MUI_HEADER_TEXT "${NAME}" "$(free)"
  nsDialogs::Create 1018
  Pop $0
  Call Icon
  ${NSD_CreateLabel} 54u 4u 240u 38u "$(hello)"
  Pop $0
  ${NSD_CreateLabel} 54u 46u 240u 38u "$(yours)"
  Pop $0
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$(install)"
  nsDialogs::Show
FunctionEnd

Section "app"
  SetOutPath "$INSTDIR"
  SetOverwrite on
  ; The new one closes the old one, wherever it was started from. It says 0 when there was one, 10 when there was none.
  File "/oname=next.exe" "${SOURCE}"
  ExecWait '"$INSTDIR\next.exe" ${ARGS} --close' $Ran
  ; Somebody who has just quit by hand may still read the last sentence. That holds the file for up to 12 seconds.
  StrCpy $R2 0
  again:
    ClearErrors
    Delete "$INSTDIR\${EXE}"
    ${If} ${Errors}
      IntOp $R2 $R2 + 1
      Sleep 250
      IntCmp $R2 60 stuck again stuck
    ${EndIf}
    Goto free
  stuck:
    Delete "$INSTDIR\next.exe"
    ; It was running, so it goes on running. Nobody is left without protection because something held the file.
    ${If} $Ran == 0
      Exec '"$INSTDIR\${EXE}" ${ARGS} --quiet'
    ${EndIf}
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(stuck)" /SD IDOK
    SetErrorLevel 3
    Abort
  free:
  Rename "$INSTDIR\next.exe" "$INSTDIR\${EXE}"
  File "${LICENSE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortCut "$SMPROGRAMS\${FOLDER}.lnk" "$INSTDIR\${EXE}" "" "" "" SW_SHOWNORMAL "" "$(link)"

  WriteRegStr HKCU "${KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "${KEY}" "Publisher" "RafalOfficial"
  WriteRegStr HKCU "${KEY}" "URLInfoAbout" "https://github.com/RafalOfficial/why-is-this-so-loud"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $0

  ${If} $Update == 1
    Exec '"$INSTDIR\${EXE}" ${ARGS} --quiet --updated'
  ${ElseIf} ${Silent}
    ${If} $Ran == 0
      Exec '"$INSTDIR\${EXE}" ${ARGS} --quiet'
    ${EndIf}
  ${Else}
    Exec '"$INSTDIR\${EXE}" ${ARGS}'
  ${EndIf}
SectionEnd

Function un.onInit
  ${GetParameters} $R0
  !insertmacro Language
  ClearErrors
  ${GetOptions} $R0 "/DELETEDATA" $R1
  ${IfNot} ${Errors}
    StrCpy $Data 1
  ${EndIf}
FunctionEnd

Function un.Hello
  !insertmacro MUI_HEADER_TEXT "${NAME}" " "
  nsDialogs::Create 1018
  Pop $0
  Call un.Icon
  ${NSD_CreateLabel} 54u 4u 240u 50u "$(un.away)"
  Pop $0
  ${NSD_CreateCheckbox} 54u 60u 240u 20u "$(un.forget)"
  Pop $Box
  ${NSD_AddStyle} $Box ${BS_MULTILINE}
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$(un.remove)"
  nsDialogs::Show
FunctionEnd
Function un.Bye
  ${NSD_GetState} $Box $0
  ${If} $0 == ${BST_CHECKED}
    StrCpy $Data 1
  ${EndIf}
FunctionEnd

Section "Uninstall"
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    ExecWait '"$INSTDIR\${EXE}" ${ARGS} --close' $0
    ${If} $Data == 1
      ExecWait '"$INSTDIR\${EXE}" ${ARGS} --clean --data' $0
    ${Else}
      ExecWait '"$INSTDIR\${EXE}" ${ARGS} --clean' $0
    ${EndIf}
  ${EndIf}
  StrCpy $R2 0
  again:
    ClearErrors
    Delete "$INSTDIR\${EXE}"
    ${If} ${Errors}
      IntOp $R2 $R2 + 1
      Sleep 250
      IntCmp $R2 60 gone again gone
    ${EndIf}
  gone:
  ; Only what we put there: somebody may have picked a folder with other things in it.
  Delete /REBOOTOK "$INSTDIR\${EXE}"
  Delete "$INSTDIR\next.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${FOLDER}.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
