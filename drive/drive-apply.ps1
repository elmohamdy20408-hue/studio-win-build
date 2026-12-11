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
ClickName "Import" 0
Start-Sleep 3
$clip = Join-Path $env:GITHUB_WORKSPACE "drive\clips\1-31-gulf.mp4"
Keys $clip
Keys "{ENTER}"
Start-Sleep 8
DClick 183 172
Start-Sleep 2
Click 28 16
Start-Sleep 1
ClickName "Add selected to timeline"
Start-Sleep 4
Shot "clip-on-timeline"
Click 190 66
Start-Sleep 2
function TabVisible($name) {
  for ($k=0; $k -lt 8; $k++) { try { $e = Find $name $k } catch { return $null }
    $r = $e.Current.BoundingRectangle
    if ($r.Y -gt 55 -and $r.Y -lt 85 -and $r.X -gt 40 -and $r.X -lt 170) { return $e } }
  return $null
}
for ($t=0; $t -lt 10; $t++) { $e = TabVisible "Filters"; if ($e) { break }; Click 190 66; Start-Sleep 2 }
if ($e) { $r=$e.Current.BoundingRectangle; Click ([int]($r.X+$r.Width/2)) ([int]($r.Y+$r.Height/2)); "clicked Filters tab" } else { "Filters tab not found" }
Start-Sleep 3
Click 400 640
Start-Sleep 2
Shot "base"
function CatText($name) {
  for ($k=0; $k -lt 6; $k++) { try { $e = Find $name $k } catch { return $null }
    $r = $e.Current.BoundingRectangle
    if ($r.X -lt 110 -and $r.Y -gt 100 -and $r.Y -lt 450) { return $e } }
  return $null
}
function OpenCat($name) {
  for ($s=0; $s -lt 12; $s++) {
    $e = CatText $name
    if ($e) { $r=$e.Current.BoundingRectangle; Click ([int]($r.X+$r.Width/2)) ([int]($r.Y+$r.Height/2)); Start-Sleep 2; return $true }
    Wheel 55 300 -2; Start-Sleep 1
  }
  return $false
}
function FindCard($name) {
  for ($s=0; $s -lt 30; $s++) {
    $cards = @(CardList)
    foreach ($c in $cards) { if ($c.Name -eq $name) { return $c } }
    Wheel 183 300 2; Start-Sleep 1
  }
  return $null
}
$done = @()
foreach ($cat in $env:CATS.Split(',')) {
  if (-not (OpenCat $cat)) { "no category $cat"; continue }
  $seen = @{}
  $stale = 0
  for ($scroll=0; $scroll -lt 20; $scroll++) {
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
    if ($stale -ge 3) { break }
    Wheel 183 300 2
  }
}
$done | Out-File (Join-Path $env:OUT "cards.txt") -Encoding utf8
function NewestMp4 { Get-ChildItem "$env:USERPROFILE" -Recurse -Include *.mp4 -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch 'drive.clips' } | Sort-Object LastWriteTime -Descending | Select-Object -First 1 }
function Rendering { try { $null = Find "Rendering video"; $true } catch { $false } }
function ExportOne($cat,$name,$tag) {
  "apply $cat / $name"
  if (-not (OpenCat $cat)) { "apply failed: no category $cat"; return }
  $c = FindCard $name
  if (-not $c) { "apply failed: card $name not found"; return }
  DClick ([int]($c.X+63)) ([int]($c.Y-70))
  Start-Sleep 3
  Shot "applied-$tag"
  ClickName "Export" 0
  Start-Sleep 3
  Shot "export-dialog-$tag"
  Click 848 663
  Start-Sleep 6
  $t0 = Get-Date
  for ($i=0; $i -lt 120; $i++) {
    Start-Sleep 10
    if ($i % 18 -eq 8) { Shot "export-progress-$tag" }
    if ($i -gt 6 -and -not (Rendering)) { "render finished after $([int]((Get-Date)-$t0).TotalSeconds) s"; break }
  }
  Start-Sleep 5
  $f = NewestMp4
  if ($f) { Copy-Item $f.FullName (Join-Path $env:OUT "exported-$tag.mp4") -Force; "exported $tag = $($f.Name) $($f.Length)" } else { "no mp4 found for $tag" }
  Shot "export-finished-$tag"
  Keys "^z"; Start-Sleep 3
  Shot "after-undo-$tag"
}
foreach ($pair in $env:APPLY.Split(',')) {
  $parts = $pair.Split(':')
  ExportOne $parts[0] $parts[1] $parts[2]
}
Get-ChildItem $env:OUT -Filter *.mp4 | Select-Object Name,Length | Out-File (Join-Path $env:OUT "exports.txt")
if ($p.HasExited) { "app exited: $($p.ExitCode)" } else { Stop-Process -Id $p.Id -Force }
