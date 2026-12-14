; Drakos installer hooks (Tauri NSIS).
;
; The drakos command goes in $INSTDIR\bin, a folder of its own, so the only
; thing a PATH entry adds is `drakos`. Putting that folder on the user PATH is
; optional and asked once. The PATH itself is changed by `drakos path` (Rust),
; never by NSIS string code: NSIS strings stop at 1024 characters and would
; cut a long PATH short.
;
; Command line: /ADDTOPATH adds the folder in a silent or passive install.
; (Not /P...: the template's `GetOptions "/P"` would take it for passive mode.)

Var DrakosExit

!macro DRAKOS_ADD_TO_PATH
  nsExec::Exec '"$INSTDIR\bin\drakos.exe" path add'
  Pop $DrakosExit
  ${If} $DrakosExit != "0"
    DetailPrint "Couldn't add $INSTDIR\bin to the user PATH ($DrakosExit)."
    MessageBox MB_OK|MB_ICONEXCLAMATION "Drakos couldn't add itself to your PATH.$\r$\n$\r$\nTo run $\"drakos$\" by name, add this folder to your user PATH yourself:$\r$\n$INSTDIR\bin" /SD IDOK
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; An agent may be running `drakos mcp`: close it so the file can be replaced.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\bin\drakos.exe" "${PRODUCTNAME}"
  SetOutPath "$INSTDIR\bin"
  ; Relative to the generated script (target\release\nsis\x64\installer.nsi):
  ; target\release\drakos.exe, built by `beforeBundleCommand`.
  File "..\..\drakos.exe"
  SetOutPath "$INSTDIR"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; The first case that matches: an update changes nothing; already on the
  ; PATH changes nothing; a silent or passive install adds only with
  ; /ADDTOPATH; otherwise ask, defaulting to No.
  ${If} $UpdateMode <> 1
    nsExec::Exec '"$INSTDIR\bin\drakos.exe" path status'
    Pop $DrakosExit
    ${If} $DrakosExit != "0"
      ${If} ${Silent}
      ${OrIf} $PassiveMode = 1
        ClearErrors
        ${GetOptions} $CMDLINE "/ADDTOPATH" $DrakosExit
        ${IfNot} ${Errors}
          !insertmacro DRAKOS_ADD_TO_PATH
        ${EndIf}
      ${Else}
        MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Add Drakos to PATH?$\r$\n$\r$\nThis lets terminals and AI agents run $\"drakos$\" by name. Drakos adds one folder to your user PATH:$\r$\n$INSTDIR\bin$\r$\nIt changes nothing else, and uninstalling removes it.$\r$\n$\r$\nIf you skip this, $\"drakos$\" only works by its full path (above), or after you add that folder to PATH yourself (you can also run $\"drakos path add$\" from it later).$\r$\n$\r$\nTerminals that are already open won't see the change until you restart them." /SD IDNO IDNO drakos_path_done
        !insertmacro DRAKOS_ADD_TO_PATH
        drakos_path_done:
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; First the check that may stop a running `drakos` (an agent's `drakos mcp`).
  ; Cancelling it aborts the uninstall, so it must come before any change.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\bin\drakos.exe" "${PRODUCTNAME}"
  ; Take our folder off the user PATH (nothing happens if it isn't there).
  ; An update reinstalls straight after, so it keeps the entry.
  ${If} $UpdateMode <> 1
    nsExec::Exec '"$INSTDIR\bin\drakos.exe" path remove'
    Pop $DrakosExit
    DetailPrint "drakos path remove: $DrakosExit"
  ${EndIf}
  Delete "$INSTDIR\bin\drakos.exe"
  RMDir "$INSTDIR\bin"
!macroend
