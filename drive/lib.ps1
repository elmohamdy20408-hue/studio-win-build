Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public class W { [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(int f,int dx,int dy,int d,int e);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); }
"@
$script:n = 0
function Shot($name) { $s=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $b=New-Object System.Drawing.Bitmap $s.Width,$s.Height; $g=[System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($s.Location,[System.Drawing.Point]::Empty,$s.Size); $script:n++; $f="{0:00}-{1}.png" -f $script:n,$name; $b.Save((Join-Path $env:OUT $f)); "shot $f" }
function Click($x,$y) { [W]::SetCursorPos($x,$y) | Out-Null; Start-Sleep -Milliseconds 200; [W]::mouse_event(2,0,0,0,0); Start-Sleep -Milliseconds 80; [W]::mouse_event(4,0,0,0,0); Start-Sleep -Milliseconds 600 }
function Keys($k) { [System.Windows.Forms.SendKeys]::SendWait($k); Start-Sleep -Milliseconds 600 }
function Dump($name) {
  $root=[System.Windows.Automation.AutomationElement]::RootElement
  $cond=New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty,$script:pid2)
  $els=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,$cond)
  $lines=foreach($e in $els){ $r=$e.Current.BoundingRectangle; "$($e.Current.ControlType.ProgrammaticName)|$($e.Current.Name)|$($e.Current.AutomationId)|$($r.X),$($r.Y),$($r.Width),$($r.Height)" }
  $lines | Out-File (Join-Path $env:OUT "uia-$name.txt") -Encoding utf8
  "uia $name : $($els.Count) elements"
}
function Find($name,$nth=0) {
  $root=[System.Windows.Automation.AutomationElement]::RootElement
  $cond=New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty,$script:pid2)
  $els=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,$cond)
  $m=@(); foreach($e in $els){ if($e.Current.Name -eq $name){ $m+=$e } }
  if($m.Count -le $nth){ throw "not found: $name" }
  $m[$nth]
}
function ClickName($name,$nth=0) { $r=(Find $name $nth).Current.BoundingRectangle; Click ([int]($r.X+$r.Width/2)) ([int]($r.Y+$r.Height/2)); "clicked $name" }
function ClickEdit($i) {
  $root=[System.Windows.Automation.AutomationElement]::RootElement
  $cond=New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty,$script:pid2)
  $c2=New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Edit)
  $all=New-Object System.Windows.Automation.AndCondition($cond,$c2)
  $els=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,$all); $r=$els[$i].Current.BoundingRectangle
  Click ([int]($r.X+$r.Width/2)) ([int]($r.Y+$r.Height/2))
}
function Drag($x1,$y1,$x2,$y2) {
  [W]::SetCursorPos($x1,$y1) | Out-Null; Start-Sleep -Milliseconds 300; [W]::mouse_event(2,0,0,0,0); Start-Sleep -Milliseconds 300
  $steps=20; for($i=1;$i -le $steps;$i++){ [W]::SetCursorPos([int]($x1+($x2-$x1)*$i/$steps),[int]($y1+($y2-$y1)*$i/$steps)) | Out-Null; Start-Sleep -Milliseconds 40 }
  Start-Sleep -Milliseconds 300; [W]::mouse_event(4,0,0,0,0); Start-Sleep -Seconds 2
}
function RClick($x,$y) { [W]::SetCursorPos($x,$y) | Out-Null; Start-Sleep -Milliseconds 200; [W]::mouse_event(8,0,0,0,0); Start-Sleep -Milliseconds 80; [W]::mouse_event(16,0,0,0,0); Start-Sleep -Milliseconds 800 }
function DClick($x,$y) { Click $x $y; [W]::mouse_event(2,0,0,0,0); Start-Sleep -Milliseconds 60; [W]::mouse_event(4,0,0,0,0); Start-Sleep -Milliseconds 800 }
function Wheel($x,$y,$notches) { [W]::SetCursorPos($x,$y) | Out-Null; Start-Sleep -Milliseconds 200; [W]::mouse_event(0x0800,0,0,(-120*$notches),0); Start-Sleep -Milliseconds 900 }
function CardList() {
  $root=[System.Windows.Automation.AutomationElement]::RootElement
  $cond=New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty,$script:pid2)
  $els=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,$cond)
  foreach($e in $els){ $r=$e.Current.BoundingRectangle; if($e.Current.ControlType.ProgrammaticName -eq 'ControlType.Text' -and $r.X -gt 110 -and $r.X -lt 135 -and $r.Width -gt 100 -and $r.Width -lt 130 -and $r.Y -gt 130 -and $r.Y -lt 440 -and $e.Current.Name){ [pscustomobject]@{Name=$e.Current.Name;X=$r.X;Y=$r.Y} } }
}
