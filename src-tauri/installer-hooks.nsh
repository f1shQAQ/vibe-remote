; Take the approval hooks out of the agents' settings, so nothing points at a deleted program.
; An update runs the uninstaller too, and must keep them.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\vibe-remote-hook.exe" uninstall'
  ${EndIf}
!macroend
