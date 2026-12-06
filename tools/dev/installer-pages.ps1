# Reads and drives the pages of an NSIS installer window (plain Win32 controls) for the installer tests (8.06).
#   installer-pages.ps1 -ProcessId N -Read          the front window's title, its words, buttons and options, as JSON
#   installer-pages.ps1 -ProcessId N -Press "Next"  presses the button whose words start so (an "&" is ignored)
#   installer-pages.ps1 -ProcessId N -Toggle "Run"  ticks or unticks the box, or chooses the option, named so
#   installer-pages.ps1 -ProcessId N -Place         puts the installer's windows on the second screen (the first
#                                                   with NARRATE_TEST_SCREEN=1, when the second is in use)
# The installer's pages and any message box it shows are top-level windows of its process; the one in front is used.
param([int]$ProcessId, [switch]$Read, [string]$Press, [string]$Toggle, [switch]$Place)

$ErrorActionPreference = "Stop"
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Nsis {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, StringBuilder l);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
    // Clicks a button as the dialog sees it (WM_COMMAND, BN_CLICKED), posted: this works with the window behind
    // others, where BM_CLICK (a mouse press and release) does not, and a page change does not block the caller.
    public static void Click(IntPtr h) {
        PostMessage(GetParent(h), 0x0111, (IntPtr)(GetDlgCtrlID(h) & 0xFFFF), h);
    }

    public static List<IntPtr> Tops(uint pid) {
        var list = new List<IntPtr>();
        EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) list.Add(h); return true; }, IntPtr.Zero);
        return list;
    }
    public static List<IntPtr> Children(IntPtr top) {
        var list = new List<IntPtr>();
        EnumChildWindows(top, (h, l) => { if (IsWindowVisible(h)) list.Add(h); return true; }, IntPtr.Zero);
        return list;
    }
    public static string Class(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
    public static string Text(IntPtr h) {
        int n = (int)SendMessage(h, 0x000E, IntPtr.Zero, IntPtr.Zero); // WM_GETTEXTLENGTH
        var s = new StringBuilder(n + 1);
        SendMessage(h, 0x000D, (IntPtr)(n + 1), s); // WM_GETTEXT
        return s.ToString();
    }
    // A button's kind from its style: push button, tick box or option.
    public static string Kind(IntPtr h) {
        int t = GetWindowLong(h, -16) & 0xF;
        if (t == 2 || t == 3 || t == 5 || t == 6) return "check";
        if (t == 4 || t == 9) return "radio";
        if (t == 7) return "group";
        return "button";
    }
    public static bool Checked(IntPtr h) { return (int)SendMessage(h, 0x00F0, IntPtr.Zero, IntPtr.Zero) == 1; } // BM_GETCHECK
}
'@

$tops = [Nsis]::Tops([uint32]$ProcessId)
if (-not $tops.Count) { Write-Output '{"window":null}'; exit 0 }
# The window in front: Windows lists top-level windows front to back.
$win = $tops[0]

if ($Place) {
    $at = if ($env:NARRATE_TEST_SCREEN -eq "1") { @(300, 150) } else { @(300, -900) }
    foreach ($t in $tops) { [Nsis]::SetWindowPos($t, [IntPtr]::Zero, $at[0], $at[1], 0, 0, 0x0015) | Out-Null }
    exit 0
}

$kids = [Nsis]::Children($win)

if ($Read) {
    $texts = @(); $buttons = @(); $options = @()
    foreach ($h in $kids) {
        $class = [Nsis]::Class($h); $text = [Nsis]::Text($h)
        if ($class -eq "Button") {
            $kind = [Nsis]::Kind($h)
            if ($kind -eq "button") { $buttons += [ordered]@{ name = $text.Replace("&", ""); enabled = [Nsis]::IsWindowEnabled($h) } }
            elseif ($kind -eq "group") { if ($text) { $texts += $text } }
            else { $options += [ordered]@{ kind = $kind; name = $text.Replace("&", ""); on = [Nsis]::Checked($h); enabled = [Nsis]::IsWindowEnabled($h) } }
        }
        elseif ($class -eq "Edit") { $texts += "[field] $text" }
        elseif ($class -eq "msctls_progress32") { $texts += "[progress]" }
        elseif ($text -and $class -ne "#32770") { $texts += $text }
    }
    [ordered]@{ window = [Nsis]::Text($win); windows = $tops.Count; texts = $texts; buttons = $buttons; options = $options } | ConvertTo-Json -Depth 4 -Compress
    exit 0
}

function Find-Named($wantKinds, $words) {
    foreach ($h in $kids) {
        if ([Nsis]::Class($h) -ne "Button" -or -not [Nsis]::IsWindowEnabled($h)) { continue }
        if ($wantKinds -contains [Nsis]::Kind($h) -and [Nsis]::Text($h).Replace("&", "").StartsWith($words)) { return $h }
    }
    return [IntPtr]::Zero
}

if ($Press) {
    $b = Find-Named @("button") $Press
    if ($b -eq [IntPtr]::Zero) { Write-Output "no button"; exit 1 }
    [Nsis]::Click($b)
    Write-Output "pressed"
    exit 0
}

if ($Toggle) {
    $o = Find-Named @("check", "radio") $Toggle
    if ($o -eq [IntPtr]::Zero) { Write-Output "no option"; exit 1 }
    # A box or option changes its own state first (BM_SETCHECK), then tells the page, as a click would.
    if ([Nsis]::Kind($o) -eq "check") { [Nsis]::SendMessage($o, 0x00F1, [IntPtr]$(if ([Nsis]::Checked($o)) { 0 } else { 1 }), [IntPtr]::Zero) | Out-Null }
    else { foreach ($k in $kids) { if ([Nsis]::Class($k) -eq "Button" -and [Nsis]::Kind($k) -eq "radio") { [Nsis]::SendMessage($k, 0x00F1, [IntPtr]$(if ($k -eq $o) { 1 } else { 0 }), [IntPtr]::Zero) | Out-Null } } }
    [Nsis]::Click($o)
    Write-Output "toggled"
    exit 0
}
