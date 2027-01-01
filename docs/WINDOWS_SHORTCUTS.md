# Capture shortcuts on Windows 11

For regular use, open **Kirizen Settings → General**, select **Keep hotkeys active in the background** and choose **Apply**. Press **Ctrl+Alt+F8** to capture. You can change this combination under **Hotkeys** without changing any Windows shortcut. **Ctrl+Alt+F9** stops the listener.

To restore saved shortcuts without closing Settings, use **Start listener** in General. **Restart listener** reloads this copy’s saved bindings. **Retry** checks again after a failed start. These actions leave sign-in and unsaved edits alone. Check **Hotkeys** for the effective Win+Shift+S method. Windows Snipping Tool often reserves this shortcut. Optional fallback interception may help.

## Win+Shift+S in 0.2.1

1. Enable background hotkeys in **General**. Under **Hotkeys**, choose how this copy should handle Win+Shift+S and select **Apply**.
   - **Do not replace Windows Snipping Tool** leaves the combination alone. Choose this to release a previous replacement.
   - **Use standard hotkey registration** asks Windows for the shortcut. If Windows or another utility already holds it, Kirizen leaves it alone.
   - **Allow fallback interception if registration is unavailable** makes the same request first. If it fails, Kirizen can receive keyboard events for **all keys**, including potentially sensitive input. The listener checks the shortcut and its modifiers. It does not record, transmit or replay keystrokes. It can stop this shortcut from reaching Windows snipping. Other utilities can conflict and Windows can silently remove interception. Select **Allow fallback** to consent, or **Keep standard method** to decline and return to the standard choice. Apply to save changes.
   - **Apply** saves the preference and checks the listener automatically. **Settings saved** confirms the preference. The first panel shows what the running listener actually did. If background mode is off, the choice takes effect when this copy's listener starts.
   - **Refresh status** checks again after an external change. An installed v0.2.0 listener predates method reporting. Use that copy’s settings, or stop its listener with Ctrl+Alt+F9 and enable background mode in this copy. Kirizen does not take control of a different copy.
   - **Test shortcut** waits 12 seconds for this listener to receive Win+Shift+S. Hide private content first. The ordinary capture overlay may open. Press Escape there to close it. You can cancel the test in Settings. A timeout means no activation was observed during that interval. One activation does not establish physical input provenance or guarantee future delivery.
   - To turn off interception only, select the standard method and apply. To release the shortcut, select the first choice and apply. Neither method edits Explorer settings or changes app associations.
2. The choice applies whenever this listener runs, including at sign-in if you separately enable startup. Another utility or Windows can interfere. If the combination stops working, use your ordinary shortcut and choose **Apply** again to retry registration and replace a missing hook. If the listener reports that it released Win+Shift+S after a launch failure, check that the package is intact and choose **Apply** after repair. Kirizen keeps the saved choice.

## Add Print Screen

Print Screen is experimental and off by default. While the listener is running, it can start the same capture as your usual shortcut. You keep both shortcuts.

1. In **Windows Settings → Accessibility → Keyboard**, note the current [Print Screen setting](https://support.microsoft.com/en-us/accessibility/windows/keyboard-shortcuts-in-windows). Turn **Use the Print Screen button to open screen snipping** off first. If you prefer to keep it on or your organization manages it, use your usual Kirizen shortcut.
2. In **Kirizen Settings → Hotkeys**, select **Also try Print Screen · experimental**. Enable background hotkeys under **General** and choose **Apply**. In the setup wizard, use **Launch** and **Hotkeys**, then **Finish**. Confirm the Print Screen request when prompted. Starting the listener at sign-in is a separate choice.
3. Before trying the key, hide private content on **every display** and save anything important from the clipboard. If another app or Windows handles Print Screen, it may [copy the entire screen to the clipboard](https://support.microsoft.com/en-us/windows/apps/use-snipping-tool-to-capture-screenshots) outside Kirizen's privacy controls. This can also happen after the listener exits.
4. With another app focused, press **Print Screen** once without modifiers. If the Kirizen selection overlay opens, press **Esc** to cancel. A successful registration alone cannot guarantee which app receives the key.

**If the shortcut fails**, clear Print Screen in Kirizen, enable background hotkeys and apply again. A conflict at startup can prevent the listener from starting at all. A conflict while changing a running listener normally leaves the previous bindings active. If the main shortcut is also busy, choose a different combination. Check other capture apps and keyboard utilities. You can always launch **Kirizen Capture** directly.

**To undo the change**, clear Print Screen in Kirizen and apply to keep your usual shortcut. To reset both choices, select **Restore Windows shortcuts** and apply. This turns off Kirizen's Print Screen option, resets capture to Ctrl+Alt+F8 and stops the listener. Disable sign-in startup separately if needed. In either case, **restore the Windows keyboard setting yourself** to its previous state. Kirizen never changes it, including on uninstall.

## Capture without a background listener

Open **Kirizen Capture** from Start or run `kirizen.exe` in the portable folder. For a keyboard launcher, create your own desktop shortcut to `kirizen.exe`. Under **Properties → Shortcut → Shortcut key**, choose an unused combination and apply. Clear the field or remove your link to undo it. Keep the executable in a stable location.

The [Windows Shell](https://learn.microsoft.com/en-us/windows/win32/shell/links) handles this launch. It depends on Explorer and shortcut availability. The [shortcut flags](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishelllinkw-gethotkey) include Ctrl, Alt and Shift with no Windows-key modifier. An exited Kirizen process holds no shortcut. The [installer](../packaging/kirizen.iss) assigns no shortcut keys to its links.

## Why Kirizen leaves Windows shortcuts alone

[Windows assigns](https://support.microsoft.com/en-us/accessibility/windows/keyboard-shortcuts-in-windows) **Win+Shift+S** to image selection, **Win+Shift+R** to video selection, **Win+S** to Search and **Win+R** to Run. The Print Screen switch controls a separate key. Kirizen leaves these combinations, **Alt+Print Screen** and **Win+Print Screen** alone.

The [listener](../src/bin/kirizen-listener.rs) uses [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) with repeat suppression. It waits for Windows to send `WM_HOTKEY` for a registered combination. Plain Print Screen has a separate ID and uses [VK_SNAPSHOT](https://learn.microsoft.com/en-us/windows/win32/inputdev/virtual-key-codes). Windows reserves Windows-key shortcuts and normally rejects registration conflicts. Microsoft describes an exception for some OS defaults including Print Screen when the registering app has a foreground window. That gives a background listener no guarantee of exclusive delivery.

### Explorer preferences and policies

Some [ShareX users](https://github.com/ShareX/ShareX/issues/7052) report that the per-user `DisabledHotkeys` string under `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced` changes shortcut behavior after restarting Explorer or signing in again. The reported `S` value specifies a letter without distinguishing Shift. Trying to disable **Win+Shift+S** can also disable **Win+S**. Applying the same idea to `R` risks losing **Win+R**. Disabling a Windows action grants no shortcut to another app.

Results vary by build and environment. One [Enterprise 24H2 report](https://learn.microsoft.com/en-us/answers/questions/6104873/snipping-tool-and-win-shift-s-shortcut-restriction) still saw snipping after a reboot. These are community reports. Microsoft's documented [NoWindowsHotKeys policy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-windowsexplorer#nowindowshotkeys) affects Windows-key shortcuts broadly.

Kirizen leaves these values untouched and never restarts Explorer. Overwriting or deleting a shared value can erase unrelated preferences. Recovery from an earlier manual edit requires knowing whether the value existed, its original type and complete contents, and preserving later changes by other tools or administrators. Kirizen's reset cannot reconstruct that state.

### Keyboard hooks and remapping

A [low-level keyboard hook](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc) (`WH_KEYBOARD_LL`) receives unrelated keystrokes, including potentially sensitive input. Its thread must pump messages and respond on the input path even when no shortcut matches. Suppression can interfere with other apps. Windows can silently remove a slow hook after the configured timeout, capped at one second on Windows 11.

[Hook scope](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowshookexw) is limited to the caller's desktop. Replaying a remapped key with [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput) is subject to integrity-level restrictions. Even [PowerToys Keyboard Manager](https://learn.microsoft.com/en-us/windows/powertoys/keyboard-manager) needs a running process and documents conflicts with other hooks, elevated apps and password screens. Kirizen uses no keyboard hook, key replay or elevation for shortcuts.

### File and protocol associations

[Default apps](https://support.microsoft.com/en-us/windows/apps/change-default-apps-in-windows) choose how files or links open. Associating PNG files with an editor gives it no capture shortcut. Microsoft's [ms-screenclip protocol](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-snipping-tool) describes calling Snipping Tool for images or video. It documents no way to assign the snipping keys to Kirizen. Protocol 1.2 also has package identity requirements for callbacks and file token redemption. Kirizen leaves file and protocol handlers unchanged.

### Source comparisons

- **ShareX v17.1.0** defines separate [Print Screen combinations and failure reporting](https://github.com/ShareX/ShareX/blob/v17.1.0/ShareX/HotkeyManager.cs#L177-L209). Its [hotkey window](https://github.com/ShareX/ShareX/blob/v17.1.0/ShareX.HelpersLib/Input/HotkeyForm.cs#L42-L108) calls Windows registration and unregistration APIs and handles hotkey messages.
- **Greenshot v1.4.577 preview** uses its own [RegisterHotKey method](https://github.com/greenshot/greenshot/blob/v1.4.577-gc51715c05e/src/Greenshot.Base/Core/HotkeyManager.cs#L280-L309) to subscribe to keyboard hook events. Its [matcher](https://github.com/greenshot/greenshot/blob/v1.4.577-gc51715c05e/src/Greenshot.Base/Core/HotkeyManager.cs#L92-L214) marks matching input handled. An [earlier installer change](https://github.com/greenshot/greenshot/pull/484/files) also offered to change Windows' Print Screen preference.

These are source observations. For Kirizen's native coverage, distinguish registration, background key delivery, actual overlay activation, conflict recovery and release on quit in the [capability matrix](research/phase_13/MATRIX.md).

## Build 26300 observation

[Temporary registration](research/phase_13/registrations.json) succeeded twice for Ctrl+Alt+F8 and Print Screen. Win+Shift+S, Win+S, Win+Shift+R and Win+E returned 1409. Explorer DisabledHotkeys and the keyboard PrintScreenKeyForSnippingEnabled value were absent before and after the probe. An absent value gives no proof of the switch's effective state.

A separate [listener fixture](research/phase_13/hotkey.jsonl) checked legacy settings, conflict refusal, successful rebinding, both routes, cancellation, reset and exit. During the Print Screen registration the competing registration returned false with last error zero after explicit clearing. The harness therefore records the refusal without assuming a specific Windows error. The fixture posted WM_HOTKEY to the verified process thread. It did not inject Print Screen, Win+Shift+S or unrelated Windows shortcuts into the owner's session.

For background delivery, duplicate suppression, modifier ordering and Windows behavior after release, use a disposable, offline Windows desktop with private clipboard, synthetic content and no sharing. Observe both applications and the OS clipboard before and after key-down, repeat and release. Repeat with the accessibility switch in each state. A separate disposable profile would be necessary to vary DisabledHotkeys, compare Win+S plus other S chords and observe Explorer restart or sign-in behavior. Never infer this behavior from an unmodified production profile. There is no advanced hook or registry mode to benchmark or uninstall.
