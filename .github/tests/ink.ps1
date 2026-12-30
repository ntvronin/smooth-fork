# A see-through bar over a picture that is bright on the left and dark on the right: words must be read on both.
param([string]$Smooth, [string]$Out)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool SystemParametersInfo(uint a, uint b, string s, uint f);
}
"@
[void][U]::SetProcessDPIAware()
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
function Wall($left, $right) {
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height; $g = [Drawing.Graphics]::FromImage($i)
  $l = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb($left, $left, $left)); $r = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb($right, $right, $right))
  $g.FillRectangle($l, 0, 0, $b.Width / 2, $b.Height); $g.FillRectangle($r, $b.Width / 2, 0, $b.Width / 2, $b.Height)
  $f = "$env:TEMP\wall-$left-$right.png"; $i.Save($f); [void][U]::SystemParametersInfo(20, 0, $f, 3)
}
function Shot($n) {
  $i = New-Object Drawing.Bitmap $b.Width, 110; $g = [Drawing.Graphics]::FromImage($i)
  $g.CopyFromScreen(0, 0, 0, 0, $i.Size); $i.Save("$Out\$n.png"); $i
}
# How much of a part of the bar is much lighter, and much darker, than most of it.
function Marks($i, $from, $to) {
  $v = for ($x = $from; $x -lt $to; $x += 1) { for ($y = 14; $y -lt 44; $y += 1) { [int]$i.GetPixel($x, $y).G } }
  $m = ($v | Sort-Object)[[int]($v.Count / 2)]
  [pscustomobject]@{ Most = $m; Lighter = @($v | Where-Object { $_ -gt $m + 70 }).Count; Darker = @($v | Where-Object { $_ -lt $m - 70 }).Count }
}
$bad = 0
function Check($what, $ok) { "{0}  {1}" -f $(if ($ok) { 'OK  ' } else { 'FAIL' }), $what; if (-not $ok) { $script:bad++ } }
$dir = "$env:LOCALAPPDATA\Smooth"; New-Item -ItemType Directory -Force $dir | Out-Null
"[general]`nwelcomed = true`nlanguage = `"en`"`n[look]`ntheme = `"light`"`nglass = `"wallpaper`"`n[bar]`nedge = `"top`"`nmerged = true`nclear = 0.85`nreserve_space = true" | Set-Content "$dir\config.toml" -Encoding utf8
$shell = New-Object -ComObject Shell.Application; $shell.MinimizeAll()
Wall 200 25; Start-Sleep 3
Start-Process $Smooth; Start-Sleep 12
$i = Shot 'ink-half'
$mid = $b.Width / 2
$l = Marks $i ($mid - 330) ($mid - 60); $r = Marks $i ($mid + 60) ($mid + 330); "left $l"; "right $r"
Check 'dark words on the bright half' ($l.Darker -gt 40)
Check 'light words on the dark half' ($r.Lighter -gt 40)
Wall 25 200; Start-Sleep 6
$i = Shot 'ink-swapped'
$l = Marks $i ($mid - 330) ($mid - 60); $r = Marks $i ($mid + 60) ($mid + 330); "left $l"; "right $r"
Check 'another picture, and they turn round' ($l.Lighter -gt 40 -and $r.Darker -gt 40)
Get-Content "$dir\*.log" -Tail 20 -ErrorAction SilentlyContinue
exit $bad
