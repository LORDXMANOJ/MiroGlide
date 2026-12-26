; adb keeps running in the background and would lock its own file.
!macro StopAdb
  IfFileExists "$INSTDIR\bin\adb.exe" 0 +2
    nsExec::Exec '"$INSTDIR\bin\adb.exe" kill-server'
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro StopAdb
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro StopAdb
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; "Start with Windows" and the name on Windows notifications
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MiroGlide"
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.miroglide.app"
  ${EndIf}
!macroend
