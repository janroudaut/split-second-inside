# Reference-capture tooling for the unmodified original (docs/38-reference-captures.md).
# Run through tools/ref/ref.sh. Observes from outside only: window capture, synthetic scancodes, file listings.
param(
  [Parameter(Mandatory)][ValidateSet('launch','stop','shot','burst','cadence','keys','walk','snapshot','backupsaves','film')][string]$Action,
  [string]$Out = "$env:TEMP\ssref",
  [string]$Name = 'shot',
  [string]$Steps = '',      # keys: "key[:waitMs]" list separated by ','; walk: same, one screenshot after each
  [int]$Count = 30,
  [int]$IntervalMs = 0,
  [int]$Wait = 60,
  [string]$Hold = '',       # keys held down (comma list) for the whole burst/cadence, released at the end
  [int]$Scale = 4,          # film: integer downscale divisor of the captured area
  [string]$Schedule = '',   # film: "ms:key:down|up|press[:holdMs]" events separated by ',' (ms from the first grab)
  [string]$Region = ''      # x,y,w,h in screen pixels (cadence, burst); default = central 256x256 of the window
)
$ErrorActionPreference = 'Stop'
[Threading.Thread]::CurrentThread.CurrentCulture = [Globalization.CultureInfo]::InvariantCulture
$Game = 'C:\Program Files (x86)\Disney Interactive Studios\Split Second'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out int[] r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
'@
[void][W]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $Out | Out-Null

function Get-Game { Get-Process SplitSecond -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
function Get-Client {
  $g = Get-Game; if (-not $g) { throw 'game window not found' }
  $r = New-Object W+RECT; [void][W]::GetClientRect($g.MainWindowHandle, [ref]$r)
  $p = New-Object W+POINT; [void][W]::ClientToScreen($g.MainWindowHandle, [ref]$p)
  @($p.X, $p.Y, ($r.R - $r.L), ($r.B - $r.T))
}
function Grab($x, $y, $w, $h) {
  $b = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($x, $y, 0, 0, $b.Size); $g.Dispose(); $b
}
function Shot($file) { $c = Get-Client; $b = Grab $c[0] $c[1] $c[2] $c[3]; $b.Save($file, [System.Drawing.Imaging.ImageFormat]::Png); $b.Dispose(); "$file ($($c[2])x$($c[3]))" }
function Get-Rect {
  if ($Region) { return ($Region -split ',' | ForEach-Object { [int]$_ }) }
  $c = Get-Client; @(($c[0] + [int]($c[2] / 2) - 128), ($c[1] + [int]($c[3] / 2) - 128), 256, 256)
}
# Scancodes (set 1); extended keys carry 0xE0 in the high byte.
$SC = @{ enter=0x1C; esc=0x01; space=0x39; tab=0x0F; backspace=0x0E; up=0xE048; down=0xE050; left=0xE04B; right=0xE04D;
         w=0x11; a=0x1E; s=0x1F; d=0x20; e=0x12; q=0x10; f1=0x3B; f2=0x3C; f3=0x3D; f4=0x3E; f5=0x3F; lctrl=0x1D; lshift=0x2A }
function Press($key, $holdMs = 80) {
  Assert-Game
  $sc = $SC[$key.ToLower()]; if (-not $sc) { throw "unknown key $key" }
  $ext = if ($sc -gt 0xFF) { 1 } else { 0 }; $code = [byte]($sc -band 0xFF)
  $f = 8 + $ext   # KEYEVENTF_SCANCODE | EXTENDEDKEY
  [W]::keybd_event(0, $code, $f, [UIntPtr]::Zero); Start-Sleep -Milliseconds $holdMs
  [W]::keybd_event(0, $code, $f -bor 2, [UIntPtr]::Zero)
}
function Down($keys, $up) {
  if (-not $up) { Assert-Game }
  foreach ($key in ($keys -split '[,\s]+' | Where-Object { $_ })) { $kc = $SC[$key.ToLower()]; if (-not $kc) { throw "unknown key $key" }
    $f = 8 + $(if ($kc -gt 0xFF) { 1 } else { 0 }) + $(if ($up) { 2 } else { 0 }); [W]::keybd_event(0, [byte]($kc -band 0xFF), $f, [UIntPtr]::Zero) }
}
function Focus { $g = Get-Game; if ($g) { [void][W]::SetForegroundWindow($g.MainWindowHandle) } }
function InGame { $g = Get-Game; [bool]($g -and [W]::GetForegroundWindow() -eq $g.MainWindowHandle) }
function Assert-Game { for ($k = 0; $k -lt 5 -and -not (InGame); $k++) { Focus; Start-Sleep -Milliseconds 100 }; if (-not (InGame)) { throw 'game window is not in the foreground: no key sent' } }
function Hash($bmp) {
  $ms = New-Object IO.MemoryStream; $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Bmp)
  $h = [BitConverter]::ToString([Security.Cryptography.MD5]::Create().ComputeHash($ms.ToArray())).Replace('-', ''); $ms.Dispose(); $h
}

switch ($Action) {
  'launch' {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    Start-Process "$Game\SplitSecond.exe" -WorkingDirectory $Game
    while (-not (Get-Game) -or (Get-Game).MainWindowTitle -ne 'Split/Second') {
      if ($sw.Elapsed.TotalSeconds -gt $Wait) { throw 'window timeout' }; Start-Sleep -Milliseconds 100 }
    "window_after_s`t{0:F2}" -f $sw.Elapsed.TotalSeconds
    $c = Get-Client; "client`t$($c -join ',')"
  }
  'stop' { Stop-Process -Name SplitSecond -Force -ErrorAction SilentlyContinue; 'stopped' }
  'shot' { Shot "$Out\$Name.png" }
  'burst' {   # full-client PNGs at timestamps; IntervalMs between frames
    Focus; Down $Hold $false; $sw = [Diagnostics.Stopwatch]::StartNew(); $log = @()
    try { for ($i = 0; $i -lt $Count; $i++) {
      $t = $sw.ElapsedMilliseconds
      if ($Region) { $r = Get-Rect; $b = Grab $r[0] $r[1] $r[2] $r[3]; $b.Save(("$Out\{0}_{1:D3}.png" -f $Name, $i), [System.Drawing.Imaging.ImageFormat]::Png); $b.Dispose() }
      else { [void](Shot ("$Out\{0}_{1:D3}.png" -f $Name, $i)) }
      $log += "$i`t$t"
      $next = ($i + 1) * $IntervalMs; $d = $next - $sw.ElapsedMilliseconds; if ($d -gt 0) { Start-Sleep -Milliseconds $d } } } finally { Down $Hold $true }
    $log
  }
  'cadence' {  # grab a small region as fast as possible; one row per grab: index, time_us, hash. Python derives the cadence.
    $r = Get-Rect; $sw = [Diagnostics.Stopwatch]::StartNew(); $rows = New-Object Collections.Generic.List[string]
    "region`t$($r -join ',')"
    Focus; Down $Hold $false; $sw.Restart()
    try { for ($i = 0; $i -lt $Count; $i++) {
      $b = Grab $r[0] $r[1] $r[2] $r[3]; $t = $sw.Elapsed.TotalMilliseconds * 1000
      $rows.Add(("{0}`t{1:F0}`t{2}" -f $i, $t, (Hash $b))); $b.Dispose() } } finally { Down $Hold $true }
    $rows
  }
  'film' {  # timestamped frames kept in memory (saving never stretches the interval), scaled by 1/$Scale; key events on a schedule
    # Schedule times are ms from the first grab, or "g<ms>" from the go detector (the top letterbox band turns from black to picture).
    # Every key goes through Assert-Game; on loss of the foreground the film stops and all scheduled keys are released.
    $c = Get-Client; $r = if ($Region) { Get-Rect } else { $c }; $w = [int]($r[2] / $Scale); $h = [int]($r[3] / $Scale)
    $ev = @(); if ($Schedule) { foreach ($e in $Schedule -split ',') { $p = $e -split ':'; $rel = $p[0].StartsWith('g'); $ev += ,@([int]($p[0].TrimStart('g')), $p[1], $p[2], $(if ($p.Count -gt 3) { [int]$p[3] } else { 80 }), $rel, $false) } }
    $held = @($ev | Where-Object { $_[2] -eq 'down' } | ForEach-Object { $_[1] })
    $frames = New-Object Collections.Generic.List[object]; $times = New-Object Collections.Generic.List[double]; $state = New-Object Collections.Generic.List[string]
    $full = New-Object System.Drawing.Bitmap $r[2], $r[3]; $gf = [System.Drawing.Graphics]::FromImage($full)
    $strip = New-Object System.Drawing.Bitmap $c[2], 1; $gs = [System.Drawing.Graphics]::FromImage($strip); $band = [int]($c[3] * 0.06)
    $gm = Get-Game; $hwnd = $gm.MainWindowHandle; $seenBlack = $false; $runStart = -1.0; $goAt = -1.0; $st = 'fg'
    try {
      Focus; Start-Sleep -Milliseconds 300; Down $Hold $false; $sw = [Diagnostics.Stopwatch]::StartNew()
      for ($i = 0; $i -lt $Count; $i++) {
        $t = $sw.Elapsed.TotalMilliseconds
        if ([W]::GetForegroundWindow() -ne $hwnd -or [W]::IsIconic($hwnd)) { "end`t{0:F0}`tbg" -f $t; break }
        if ($i % 15 -eq 0 -and -not (Get-Game)) { "end`t{0:F0}`tgone" -f $t; break }
        $gs.CopyFromScreen($c[0], $c[1] + $band, 0, 0, $strip.Size); $lum = 0; for ($k = 1; $k -le 16; $k++) { $px = $strip.GetPixel([int]($c[2] * $k / 17), 0); $lum += $px.R + $px.G + $px.B }; $lum = $lum / 48
        if ($lum -lt 8) { $seenBlack = $true; $runStart = -1.0 }
        elseif ($lum -gt 25 -and $seenBlack -and $goAt -lt 0) { if ($runStart -lt 0) { $runStart = $t } elseif ($t - $runStart -ge 1500) { $goAt = $runStart; "go`t{0:F0}" -f $goAt } }
        foreach ($e in $ev) { if (-not $e[5] -and (($e[4] -and $goAt -ge 0 -and $t -ge $goAt + $e[0]) -or (-not $e[4] -and $t -ge $e[0]))) { $e[5] = $true
            switch ($e[2]) { 'down' { Down $e[1] $false } 'up' { Down $e[1] $true } 'press' { Press $e[1] $e[3] } }; "key`t{0:F0}`t{1}:{2}" -f $sw.Elapsed.TotalMilliseconds, $e[1], $e[2] } }
        $gf.CopyFromScreen($r[0], $r[1], 0, 0, $full.Size)
        if ($Scale -gt 1) { $b = New-Object System.Drawing.Bitmap $w, $h; $g = [System.Drawing.Graphics]::FromImage($b); $g.InterpolationMode = 'Bilinear'; $g.CompositingQuality = 'HighSpeed'; $g.DrawImage($full, 0, 0, $w, $h); $g.Dispose() }
        else { $b = $full.Clone() }
        $frames.Add($b); $times.Add($t); $state.Add($(if ($lum -lt 8) { 'black' } else { 'fg' }))
        $next = ($i + 1) * $IntervalMs; $d = $next - $sw.ElapsedMilliseconds; if ($d -gt 0) { Start-Sleep -Milliseconds $d } }
    } finally { Down $Hold $true; Down ($held -join ',') $true; $gf.Dispose(); $full.Dispose(); $gs.Dispose(); $strip.Dispose() }
    for ($i = 0; $i -lt $frames.Count; $i++) { $frames[$i].Save(("$Out\{0}_{1:D3}.png" -f $Name, $i), [System.Drawing.Imaging.ImageFormat]::Png); $frames[$i].Dispose(); "{0}`t{1:F0}`t{2}" -f $i, $times[$i], $state[$i] }
  }
  'keys' { Focus; foreach ($s in $Steps -split ',') { $k, $w, $hd = $s -split ":"; Press $k $(if ($hd) { [int]$hd } else { 300 }); Start-Sleep -Milliseconds ([int]($(if ($w) { $w } else { 800 }))) } }
  'walk' { Focus; $n = 0; [void](Shot ("$Out\{0}_{1:D2}_start.png" -f $Name, $n))
    foreach ($s in $Steps -split ',') { $n++; $k, $w, $hd = $s -split ":"; Focus; Press $k $(if ($hd) { [int]$hd } else { 300 }); Start-Sleep -Milliseconds ([int]($(if ($w) { $w } else { 1500 })))
      Shot ("$Out\{0}_{1:D2}_{2}.png" -f $Name, $n, $k) } }
  'snapshot' {  # file listing of user-writable locations + install folder metadata (read-only; other roots depth<=3): path, size, mtime, atime
    $roots = @($env:APPDATA, $env:LOCALAPPDATA, "$env:USERPROFILE\Documents", "$env:USERPROFILE\Saved Games", "$env:USERPROFILE\AppData\LocalLow",
               $env:ProgramData, "$env:PUBLIC\Documents", $env:TEMP, $Game)
    $skip = '\\(Packages|Microsoft|Google|Temp|Mozilla|npm|pip|NuGet|Programs|Adobe|Spotify|Discord|Steam|JetBrains|Code|Slack|CrashDumps|D3DSCache|Comms|ConnectedDevices|OneDrive|Package Cache|WinGet|Docker)(\\|$)'
    $stack = New-Object Collections.Stack; $roots | Where-Object { Test-Path $_ } | ForEach-Object { $stack.Push($_); $stack.Push(0) }
    while ($stack.Count) { $dep = $stack.Pop(); $d = $stack.Pop()
      try { foreach ($f in [IO.Directory]::EnumerateFiles($d)) { $i = New-Object IO.FileInfo $f
              "{0}`t{1}`t{2:o}`t{3:o}" -f $f, $i.Length, $i.LastWriteTimeUtc, $i.LastAccessTimeUtc }
            foreach ($s in [IO.Directory]::EnumerateDirectories($d)) { if (($s -notmatch $skip -and $dep -lt 3) -or $s -like "$Game*") { $stack.Push($s); $stack.Push($dep + 1) } } } catch {} }
    foreach ($k in 'HKCU:\Software','HKLM:\SOFTWARE\WOW6432Node') {
      Get-ChildItem $k -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match 'Disney|Black Rock|Split|SecuROM|Sony' } | ForEach-Object { "REG`t$($_.Name)" } }
  }
  'backupsaves' { $d = "$env:USERPROFILE\Documents\Disney Interactive Studios"; Copy-Item $d "$Out\saves_backup" -Recurse -Force; "copied $d" }
}
