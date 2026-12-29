# A window whose whole face can be dragged away as a file.
param([string]$File)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form
$f.Text = 'drag source'; $f.StartPosition = 'Manual'; $f.Location = '100,100'; $f.Size = '700,400'; $f.BackColor = 'SteelBlue'
$f.Add_MouseDown({
  $d = New-Object Windows.Forms.DataObject
  $l = New-Object Collections.Specialized.StringCollection; [void]$l.Add($File)
  $d.SetFileDropList($l)
  [void]$f.DoDragDrop($d, 'Copy')
})
[Windows.Forms.Application]::Run($f)
