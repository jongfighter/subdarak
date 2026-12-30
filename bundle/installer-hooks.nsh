; 바꾸거나 지우기 전에 창, 본체, 엔진을 끝낸다.
!macro NSIS_HOOK_PREINSTALL
  ${If} ${FileExists} "$INSTDIR\subdarak-cli.exe"
    ; 트레이에 숨은 창이 있으면 파일을 바꿀 수 없다.
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM subdarak.exe'
    Pop $0
    nsExec::Exec '"$INSTDIR\subdarak-cli.exe" quit'
    Pop $0
    ; 막 닫히는 중이면 아래에서 권한이 없다며 그만둘 수 있다.
    Sleep 1000
    !insertmacro CheckIfAppIsRunning "$INSTDIR\subdarak-cli.exe" "subdarak"
  ${EndIf}
!macroend

; 더 옛 판이 깔려 있으면 묻지 않고 바꾼다. 옛 판을 먼저 제거하는 길로 가면 설정과 AI 까지 지우기 쉽다.
; 이 매크로는 변수를 다 만든 뒤, 창을 만드는 함수가 생기기 전에 놓인다.
!macro NSIS_HOOK_PREFINISHPAGE
  Var Upgrade
  !define MUI_CUSTOMFUNCTION_GUIINIT KeepOld
  Function KeepOld
    ReadRegStr $R8 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $R8 != ""
      nsis_tauri_utils::SemverCompare "${VERSION}" $R8
      Pop $R9
      ${If} $R9 = 1
      ${AndIf} $PassiveMode <> 1
        StrCpy $Upgrade 1
        StrCpy $PassiveMode 1
        StrCpy $UpdateMode 1
      ${EndIf}
    ${EndIf}
  FunctionEnd
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $Upgrade = 1
    nsis_tauri_utils::RunAsUser "$INSTDIR\subdarak.exe" ""
    Pop $0
    ; 로그인한 사람이 없어(ssh) 창을 못 열면, 자동 시작으로 등록한 본체를 다시 켠다.
    ${If} $0 <> 0
      nsExec::Exec '"$SYSDIR\schtasks.exe" /run /tn subdarak'
      Pop $0
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} ${FileExists} "$INSTDIR\subdarak-cli.exe"
    ; 트레이에 숨은 창이 있으면 파일을 바꿀 수 없다.
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM subdarak.exe'
    Pop $0
    nsExec::Exec '"$INSTDIR\subdarak-cli.exe" quit'
    Pop $0
    ; 막 닫히는 중이면 아래에서 권한이 없다며 그만둘 수 있다.
    Sleep 1000
    !insertmacro CheckIfAppIsRunning "$INSTDIR\subdarak-cli.exe" "subdarak"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $PassiveMode <> 1
    IfSilent keep_data
    RMDir /r "$LOCALAPPDATA\subdarak"
    keep_data:
  ${EndIf}
!macroend
