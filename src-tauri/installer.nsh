; Tauri only removes the folder of the window. Our settings, history and action log live in another one,
; so the same "delete application data" checkbox, which starts unchecked, removes it too.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    Delete "$LOCALAPPDATA\MultiDiskCleaner\data.sqlite*"
    Delete "$LOCALAPPDATA\MultiDiskCleaner\actions.jsonl"
    RMDir "$LOCALAPPDATA\MultiDiskCleaner"
  ${EndIf}
!macroend
