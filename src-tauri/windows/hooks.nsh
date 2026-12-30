; Tauri's own check only sees a copy that runs from the folder being installed to.
; The app holds this mutex (transport.rs, claim) from any folder and under any file name.
!macro NSIS_HOOK_PREINSTALL
  ; Without anyone to ask, leave it to Tauri's check.
  IfSilent not_running
  StrCmp $PassiveMode 1 not_running
  look_again:
    System::Call 'kernel32::OpenMutexW(i 0x100000, i 0, w "qk100-configurator") p .r0'
    StrCmp $0 0 not_running
    System::Call 'kernel32::CloseHandle(p r0)'
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${PRODUCTNAME} is running. Right-click its icon by the Windows clock, choose Exit, then select Retry." IDRETRY look_again
    Abort "${PRODUCTNAME} is running. Nothing was installed."
  not_running:
!macroend
