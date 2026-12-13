; OpenStage Narrate's additions to Tauri's installer (tauri.conf.json: bundle.windows.nsis.installerHooks).

; After the files are copied, the program file must be the one this installer carries. Windows can keep the old file
; in use for a moment after the program was closed (the program saving its book as it ends, a virus scanner looking
; at it), and the copy is then skipped without a word, leaving the old program in place under the new version's name.
; So the version of the file now installed is compared with the version built into this installer, and the file is
; copied again every half second for up to 30 seconds. If it still cannot be replaced, the installer says so and ends
; with an error (exit code 2) rather than reporting success. A reinstall of the same version cannot be told apart this
; way and is not checked.
;
; Tauri writes the entry in Settings, Apps (with the new version) before this hook runs, so when the update fails the
; entry is set back to the version it showed before: Settings must not say the update happened. That version is read
; before anything is installed (NSIS_HOOK_PREINSTALL), because the old program file itself may not be readable when it
; cannot be written. (Checked by tools/dev/drive-locked-update.mjs.)
Var NarrateVersionBefore

!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $NarrateVersionBefore SHCTX "${UNINSTKEY}" "DisplayVersion"
!macroend

; Shortcuts on an update. A hub, an app's own update, or anything that runs this installer with /UPDATE installs over a
; program it finds already there, and Tauri's installer then keeps the shortcuts that exist but makes none. A program whose
; folder was there without any shortcut would stay without a Start menu entry or a desktop icon (Prism Codebook 0.1.1 did,
; 2026-12-12). So when neither shortcut exists after an update, both are made, as a first installation makes them. A
; shortcut the person removed while the other remains is not put back, and /NS still means no shortcuts. The same block is
; in each of the suite's Tauri installers.
!macro SUITE_SHORTCUTS_AFTER_UPDATE
  ${If} $UpdateMode = 1
  ${AndIf} $NoShortcutMode <> 1
  ${AndIfNot} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
  ${AndIfNot} ${FileExists} "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  ${AndIfNot} ${FileExists} "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
    ; Tauri's own functions make the shortcuts, so they are the same as a first installation's. They make nothing in
    ; update mode, so it is set aside while they run.
    StrCpy $UpdateMode 0
    Call CreateOrUpdateStartMenuShortcut
    Call CreateOrUpdateDesktopShortcut
    StrCpy $UpdateMode 1
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro SUITE_SHORTCUTS_AFTER_UPDATE
  !getdllversion "${MAINBINARYSRCPATH}" NarrateBuilt_
  StrCpy $R8 0
  narrate_check_version:
    ClearErrors
    GetDLLVersion "$INSTDIR\${MAINBINARYNAME}.exe" $R0 $R1
    IntOp $R2 $R0 >> 16
    IntOp $R2 $R2 & 0xFFFF
    IntOp $R3 $R0 & 0xFFFF
    IntOp $R4 $R1 >> 16
    IntOp $R4 $R4 & 0xFFFF
    StrCmp "$R2.$R3.$R4" "${NarrateBuilt_1}.${NarrateBuilt_2}.${NarrateBuilt_3}" narrate_version_ok
    IntCmp $R8 60 narrate_version_failed
    IntOp $R8 $R8 + 1
    Sleep 500
    SetOutPath "$INSTDIR"
    SetOverwrite try
    File "${MAINBINARYSRCPATH}"
    SetOverwrite on
    Goto narrate_check_version
  narrate_version_failed:
    ; Settings, Apps shows the version it showed before (none when the older version was uninstalled first).
    StrCmp $NarrateVersionBefore "" +2
    WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" $NarrateVersionBefore
    IfSilent +2
    MessageBox MB_ICONSTOP|MB_OK "OpenStage Narrate could not be updated: Windows is still using the old program file. Restart the computer, then run this installer again. Your books are not affected."
    SetErrorLevel 2
    Abort
  narrate_version_ok:
!macroend
