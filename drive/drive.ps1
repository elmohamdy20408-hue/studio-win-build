. "$PSScriptRoot/lib.ps1"
$exe = $env:EXE; $dir = Split-Path $exe
$p = Start-Process -FilePath $exe -WorkingDirectory $dir -PassThru -RedirectStandardError (Join-Path $env:OUT "err.txt")
$script:pid2 = $p.Id
Start-Sleep 15
Shot "welcome"
ClickName "New project" 0
Start-Sleep 2
ClickEdit 0; Keys "^a"; Keys "GulfReel"
Shot "new-project-filled"
ClickName "Create"
Start-Sleep 6
Shot "empty-timeline"
ClickName "Import" 0
Start-Sleep 3
Shot "import-dialog"; Dump "import-dialog"
$clip = Join-Path $env:GITHUB_WORKSPACE "drive\clips\1-31-gulf.mp4"
Keys $clip
Keys "{ENTER}"
Start-Sleep 8
Shot "clip-imported"
DClick 183 172
Start-Sleep 2
Click 28 16
Start-Sleep 1
ClickName "Add selected to timeline"
Start-Sleep 4
Shot "clip-on-timeline"; Dump "clip-on-timeline"
Click 190 66
Start-Sleep 2
Shot "more-tabs"
Click 400 640
Start-Sleep 2
function TabVisible($name) {
  for ($k=0; $k -lt 8; $k++) {
    try { $e = Find $name $k } catch { return $null }
    $r = $e.Current.BoundingRectangle
    if ($r.Y -gt 55 -and $r.Y -lt 85 -and $r.X -gt 40 -and $r.X -lt 170) { return $e }
  }
  return $null
}
for ($t=0; $t -lt 10; $t++) {
  $e = TabVisible "Filters"
  if ($e) { break }
  Click 190 66
  Start-Sleep 2
}
if ($e) { $r=$e.Current.BoundingRectangle; Click ([int]($r.X+$r.Width/2)) ([int]($r.Y+$r.Height/2)); "clicked Filters tab" } else { "Filters tab not found" }
Start-Sleep 3
Shot "base"
$seen = @{}
$done = @()
foreach ($cat in $env:CATS.Split(',')) {
  try { ClickName $cat 0 } catch { "no category $cat"; continue }
  Start-Sleep 2
  $stale = 0
  for ($scroll=0; $scroll -lt 40; $scroll++) {
    $cards = @(CardList)
    $new = 0
    foreach ($c in $cards) {
      $key = "$cat/$($c.Name)"
      if ($seen.ContainsKey($key)) { continue }
      $seen[$key] = 1; $new++
      Click ([int]($c.X+63)) ([int]($c.Y-70))
      Start-Sleep 2
      $safe = ($c.Name -replace '[^A-Za-z0-9]','_')
      Shot ("p-" + $cat + "-" + $safe)
      $done += "$cat|$($c.Name)"
    }
    if ($new -eq 0) { $stale++ } else { $stale = 0 }
    if ($stale -ge 4) { break }
    Wheel 183 300 2
  }
}
$done | Out-File (Join-Path $env:OUT "cards.txt") -Encoding utf8
if ($p.HasExited) { "app exited: $($p.ExitCode)" } else { Stop-Process -Id $p.Id -Force }
