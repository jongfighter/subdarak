; 바꾸거나 지우기 전에 창, 본체, 엔진을 끝낸다.
!macro NSIS_HOOK_PREINSTALL
  ${If} ${FileExists} "$INSTDIR\subdarak-cli.exe"
    ; 트레이에 숨은 창이 있으면 파일을 바꿀 수 없다.
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM subdarak.exe'
    Pop $0
    nsExec::Exec '"$INSTDIR\subdarak-cli.exe" quit'
    Pop $0
    !insertmacro CheckIfAppIsRunning "$INSTDIR\subdarak-cli.exe" "subdarak"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} ${FileExists} "$INSTDIR\subdarak-cli.exe"
    ; 트레이에 숨은 창이 있으면 파일을 바꿀 수 없다.
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM subdarak.exe'
    Pop $0
    nsExec::Exec '"$INSTDIR\subdarak-cli.exe" quit'
    Pop $0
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
