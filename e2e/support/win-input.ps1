# Real mouse input for the e2e suite on Windows: what WebDriver can't do
# (drag a window, resize it from its edge). Reads the Drakos window's client
# area in screen pixels and its minimised/maximised state.
#   rect | state | restore | drag x1 y1 x2 y2 | dblclick x y | probe x y [x y ...]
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
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  /// What sits at screen point (x, y): the window's class, whether it belongs to Drakos, and its hit-test answer.
  public static string Probe(IntPtr drakos, int x, int y) {
    var w = WindowFromPoint(new POINT { X = x, Y = y });
    var cls = new System.Text.StringBuilder(128); GetClassName(w, cls, 128);
    long hit = (long)SendMessage(w, 0x0084, IntPtr.Zero, (IntPtr)((y << 16) | (x & 0xFFFF)));
    return x + "," + y + ": " + cls + (GetAncestor(w, 2) == drakos ? " (drakos)" : " (other)") + " hit=" + hit;
  }
  [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  static void Send(INPUT i) {
    if (SendInput(1, new[] { i }, Marshal.SizeOf(typeof(INPUT))) != 1)
      throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error(), "SendInput failed");
  }
  public static void Button(bool down) {
    var i = new INPUT { type = 0 };
    i.mi.flags = down ? 0x0002u : 0x0004u; // LEFTDOWN / LEFTUP
    Send(i);
  }
  /// A real pointer move to screen pixel (x, y): absolute, over the whole virtual desktop.
  public static void Move(int x, int y) {
    int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
    var i = new INPUT { type = 0 };
    i.mi.dx = (int)Math.Round((x - vx) * 65535.0 / (vw - 1));
    i.mi.dy = (int)Math.Round((y - vy) * 65535.0 / (vh - 1));
    i.mi.flags = 0x0001u | 0x8000u | 0x4000u; // MOVE | ABSOLUTE | VIRTUALDESK
    Send(i);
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
  "probe" {
    $wr = New-Object DrakosInput+RECT
    [void][DrakosInput]::GetWindowRect($h, [ref]$wr)
    "window rect " + $wr.L + "," + $wr.T + "," + $wr.R + "," + $wr.B
    for ($i = 0; $i -lt $Points.Length; $i += 2) { [DrakosInput]::Probe($h, $Points[$i], $Points[$i + 1]) }
  }
  "state" {
    @{ minimized = [DrakosInput]::IsIconic($h); maximized = [DrakosInput]::IsZoomed($h) } | ConvertTo-Json -Compress
  }
  "restore" { [void][DrakosInput]::ShowWindow($h, 9) } # SW_RESTORE
  "drag" {
    $x1, $y1, $x2, $y2 = $Points
    [void][DrakosInput]::SetForegroundWindow($h)
    [void][DrakosInput]::SetCursorPos($x1, $y1); Start-Sleep -Milliseconds 150
    [DrakosInput]::Move($x1, $y1); Start-Sleep -Milliseconds 100
    [DrakosInput]::Button($true); Start-Sleep -Milliseconds 150
    # A first small step past the app's 4 px drag threshold, then a pause while the
    # system's move or resize loop starts, then the rest of the way.
    $sx = [Math]::Sign($x2 - $x1) * 4; $sy = [Math]::Sign($y2 - $y1) * 4
    [DrakosInput]::Move($x1 + $sx, $y1 + $sy); Start-Sleep -Milliseconds 400
    foreach ($i in 1..20) {
      [DrakosInput]::Move([int]($x1 + ($x2 - $x1) * $i / 20), [int]($y1 + ($y2 - $y1) * $i / 20))
      Start-Sleep -Milliseconds 20
    }
    Start-Sleep -Milliseconds 150
    [DrakosInput]::Button($false); Start-Sleep -Milliseconds 300
  }
  "dblclick" {
    $x, $y = $Points
    [void][DrakosInput]::SetForegroundWindow($h)
    [void][DrakosInput]::SetCursorPos($x, $y); [DrakosInput]::Move($x, $y); Start-Sleep -Milliseconds 150
    foreach ($i in 1..2) { [DrakosInput]::Button($true); [DrakosInput]::Button($false); Start-Sleep -Milliseconds 60 }
    Start-Sleep -Milliseconds 300
  }
  default { throw "Unknown action $Action" }
}
