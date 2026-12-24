; Uninstalling ends every process of the manager, also the one that puts Defilade's own file back
; after a game with mods. Nobody would do that later, so it is done before anything is removed.
!macro NSIS_HOOK_PREUNINSTALL
  StrCpy $R9 0
  ${DoWhile} $R9 = 0
    StrCpy $R9 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --put-back' $R8
    ${If} $R8 = 2
    ${AndIfNot} ${Silent}
      ; Only advice: No goes on all the same.
      MessageBox MB_YESNO|MB_ICONEXCLAMATION "Defilade is running with mods. Close it first, or Steam will go on starting it with mods.$\r$\n$\r$\nIs it closed now?" IDNO +2
        StrCpy $R9 0
    ${EndIf}
  ${Loop}
!macroend

; Installing over an older copy ends those too. The game may still be open, so the new one takes
; over right away, without its window.
!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --look-after'
!macroend
