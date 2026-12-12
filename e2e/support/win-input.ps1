# Real mouse input for the e2e suite on Windows: what WebDriver can't do
# (drag a window, resize it from its edge). Reads the Drakos window's client
# area in screen pixels and its minimised/maximised state.
#   rect | state | restore | drag x1 y1 x2 y2 | dblclick x y
param([Parameter(Mandatory)] [string] $Action, [Parameter(ValueFromRemainingArguments)] [int[]] $Points)
$ErrorActionPreference = "Stop"

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class DrakosInput {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  // 40 bytes on x64: SendInput refuses any other size (and the union's largest member is MOUSEINPUT).
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public MOUSEINPUT mi; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);
  public static void Button(bool down) {
    var i = new INPUT { type = 0 };
    i.mi.flags = down ? 0x0002u : 0x0004u; // LEFTDOWN / LEFTUP
    if (SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT))) != 1)
      throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error(), "SendInput failed");
  }
}
"@

# [NullString]: PowerShell would pass $null to .NET as "", which no window class matches.
$h = [DrakosInput]::FindWindow([NullString]::Value, "Drakos")
if ($h -eq [IntPtr]::Zero) { throw "No Drakos window" }

switch ($Action) {
  "rect" {
    $r = New-Object DrakosInput+RECT
    [void][DrakosInput]::GetClientRect($h, [ref]$r)
    $p = New-Object DrakosInput+POINT
    [void][DrakosInput]::ClientToScreen($h, [ref]$p)
    @{ x = $p.X; y = $p.Y; width = $r.R - $r.L; height = $r.B - $r.T } | ConvertTo-Json -Compress
  }
  "state" {
    @{ minimized = [DrakosInput]::IsIconic($h); maximized = [DrakosInput]::IsZoomed($h) } | ConvertTo-Json -Compress
  }
  "restore" { [void][DrakosInput]::ShowWindow($h, 9) } # SW_RESTORE
  "drag" {
    $x1, $y1, $x2, $y2 = $Points
    [void][DrakosInput]::SetForegroundWindow($h)
    [void][DrakosInput]::SetCursorPos($x1, $y1); Start-Sleep -Milliseconds 150
    [DrakosInput]::Button($true); Start-Sleep -Milliseconds 150
    foreach ($i in 1..20) {
      [void][DrakosInput]::SetCursorPos($x1 + ($x2 - $x1) * $i / 20, $y1 + ($y2 - $y1) * $i / 20)
      Start-Sleep -Milliseconds 20
    }
    Start-Sleep -Milliseconds 150
    [DrakosInput]::Button($false); Start-Sleep -Milliseconds 300
  }
  "dblclick" {
    $x, $y = $Points
    [void][DrakosInput]::SetForegroundWindow($h)
    [void][DrakosInput]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 150
    foreach ($i in 1..2) { [DrakosInput]::Button($true); [DrakosInput]::Button($false); Start-Sleep -Milliseconds 60 }
    Start-Sleep -Milliseconds 300
  }
  default { throw "Unknown action $Action" }
}
