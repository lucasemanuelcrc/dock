; Ao desinstalar (e não ao atualizar), tira os ganchos do settings.json do Claude Code.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\dock.exe" --desconectar'
  ${EndIf}
!macroend
