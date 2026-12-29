# Drags a file over the bar with a real pointer: rested on an app, its window must come to the front.
param([string]$Smooth, [string]$Out)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [StructLayout(LayoutKind.Sequential)] public struct FI { public uint cb; public IntPtr h; public uint f, n, t; }
  [DllImport("user32.dll")] static extern bool FlashWindowEx(ref FI i);
  public static void Flash(IntPtr h) { var i = new FI { h = h, f = 2 | 12, n = 3, t = 0 }; i.cb = (uint)Marshal.SizeOf(i); FlashWindowEx(ref i); }
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static string Front() { var s = new StringBuilder(300); GetWindowText(GetForegroundWindow(), s, 300); return s.ToString(); }
}
'@
[void][U]::SetProcessDPIAware()
function Shot($n) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  $g = [Drawing.Graphics]::FromImage($i); try { $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size) } catch {}
  $i.Save("$Out\$n.png")
}
function Glide($x, $y) {
  $c = [Windows.Forms.Cursor]::Position
  1..25 | ForEach-Object { [void][U]::SetCursorPos($c.X + ($x - $c.X) * $_ / 25, $c.Y + ($y - $c.Y) * $_ / 25); [U]::mouse_event(1, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 12 }
}
function Mine {
  $all = @(Get-CimInstance Win32_Process -Filter "Name='smooth.exe'" | ForEach-Object { [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, [int]$_.ProcessId) })
  if ($all.Count -gt 1) { [Windows.Automation.OrCondition]::new([Windows.Automation.Condition[]]$all) } else { $all[0] }
}
function Bar($like) {
  $c = Mine
  foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', $c)) {
    foreach ($e in $w.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)) {
      if ($e.Current.Name -match $like) { return $e }
    }
  }
}
function All {
  $c = Mine
  foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', $c)) { foreach ($e in $w.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)) { "$($e.Current.Name) @ $($e.Current.BoundingRectangle)" } }
}
$bad = 0
function Check($what, $ok) { "{0}  {1}" -f $(if ($ok) { 'OK  ' } else { 'FAIL' }), $what; if (-not $ok) { $script:bad++ } }

$dir = "$env:LOCALAPPDATA\Smooth"; New-Item -ItemType Directory -Force $dir | Out-Null
"[general]`nwelcomed = true`nlanguage = `"en`"" | Set-Content "$dir\config.toml" -Encoding utf8
$file = "$env:TEMP\dragged.txt"; 'dragged' | Set-Content $file
1..2 | ForEach-Object { "note $_" | Set-Content "$env:TEMP\note$_.txt" }
$n1 = Start-Process notepad "$env:TEMP\note1.txt" -PassThru; Start-Sleep 3
Start-Process $Smooth; Start-Sleep 8
Start-Process powershell -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-File', "$PSScriptRoot\source.ps1", '-File', $file; Start-Sleep 6
Shot '0-start'; 'On the bar:'; All

$np = Get-Process notepad | Where-Object MainWindowHandle | Select-Object -First 1
$h = $np.MainWindowHandle; [void][U]::ShowWindow($h, 6); Start-Sleep 1
Check 'the window is away before the drag' ([U]::IsIconic($h))
$r = (Bar '^Notepad').Current.BoundingRectangle; $x = $r.X + $r.Width / 2; $y = $r.Y + $r.Height / 2

# Passing by quickly must bring nothing.
Glide 400 300; [U]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 200
Glide $x $y; Start-Sleep -Milliseconds 60; Glide 400 300; Start-Sleep 1
Check 'passing by brings nothing' ([U]::IsIconic($h))
Glide $x $y; Start-Sleep -Milliseconds 1500; Shot '1-rested'
"front: $([U]::Front())"
Check 'resting on the app brings its window' (([U]::GetForegroundWindow() -eq $h) -and -not [U]::IsIconic($h))
Start-Sleep 1
Check 'resting on does not put it away again' (([U]::GetForegroundWindow() -eq $h) -and -not [U]::IsIconic($h))
$w = [Windows.Automation.AutomationElement]::FromHandle($h).Current.BoundingRectangle
Glide ($w.X + $w.Width / 2) ($w.Y + $w.Height / 2); Start-Sleep -Milliseconds 400
[U]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 2; Shot '2-dropped'
$np.Refresh(); "title: $($np.MainWindowTitle)"
Check 'the file arrived in the window' ($np.MainWindowTitle -match 'dragged')

# Two windows: their pictures come, and resting on one brings it.
Start-Process notepad "$env:TEMP\note2.txt"; Start-Sleep 3
$hs = Get-Process notepad | Where-Object MainWindowHandle | ForEach-Object MainWindowHandle
$hs | ForEach-Object { [void][U]::ShowWindow($_, 6) }; Start-Sleep 1
$r = (Bar '^Notepad').Current.BoundingRectangle; $x = $r.X + $r.Width / 2; $y = $r.Y + $r.Height / 2
Glide 400 300; [U]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 200
Glide $x $y; Start-Sleep -Milliseconds 1500; Shot '3-two'; All | Select-String 'note2|dragged'
$p = Bar 'note2'
Check 'pictures of both windows come' ($null -ne $p)
if ($p) {
  $r = $p.Current.BoundingRectangle; Glide ($r.X + $r.Width / 2) ($r.Y + $r.Height / 2); Start-Sleep -Milliseconds 1500; Shot '4-chosen'
  "front: $([U]::Front())"
  Check 'resting on a picture brings that window' ([U]::Front() -match 'note2')
}
Glide 400 300; [U]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 1

# An app that wants the user says so beside its icon until it is looked at.
$hs | ForEach-Object { [void][U]::ShowWindow($_, 6) }; Start-Sleep 1
Glide 400 300; [U]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [U]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 1
$was = (Bar '^Notepad').Current.BoundingRectangle.Width
[U]::Flash($hs[0]); Start-Sleep 2; Shot '5-calls'
$b = (Bar '^Notepad').Current; "calls: $($b.Name), $was -> $($b.BoundingRectangle.Width)"
Check 'an app that flashes gets wider and says why' ($b.Name -match 'anh' -and $b.BoundingRectangle.Width -gt $was + 20)
[void][U]::ShowWindow($hs[0], 9); [void][U]::SetForegroundWindow($hs[0]); Start-Sleep 2; Shot '6-looked'
$b = (Bar '^Notepad').Current; "after: $($b.Name), $($b.BoundingRectangle.Width)"
Check 'looked at, it is as before' ($b.Name -notmatch 'anh' -and [Math]::Abs($b.BoundingRectangle.Width - $was) -lt 3)
Check 'no crash' (-not (Test-Path "$dir\crash.txt") -and (Get-Process smooth -ErrorAction SilentlyContinue))
if (Test-Path "$dir\crash.txt") { Get-Content "$dir\crash.txt" }
exit $bad
