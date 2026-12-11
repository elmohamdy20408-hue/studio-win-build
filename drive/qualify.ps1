# qualify.ps1 - measure how many tools in the app really open from the UI,
# apply to a real clip and produce a visible change.
#
# Derived from drive.ps1 (known-good smoke drive). Same helpers from lib.ps1.
# Output: $env:OUT\ledger.csv (one row per tool tried), $env:OUT\summary.json,
# and one screenshot pair per tool (base-*.png / card-*.png).
#
# Env in:  EXE, OUT, CATS (comma list of filter categories), TABS (comma list of
#          panel tabs, default "Filters,Transitions,Titles,Effects,Audio")
#          CLIP (path to the real clip, default drive\clips\1-31-gulf.mp4)
#          DIFF_FRACTION_MIN (default 0.005), DIFF_CHANNEL_MIN (default 8)
#          PREVIEW_XMIN (default 200) - pixels left of this are ignored (card list)
#          MAX_MINUTES (default 45)
# Usage:  $env:EXE=...; $env:OUT=...; & .\drive\qualify.ps1

. "$PSScriptRoot/lib.ps1"
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
public class ImgDiff {
  // returns {changedFraction, meanAbs} comparing two 24bpp buffers
  public static double[] Diff(byte[] a, byte[] b, int w, int h, int stride, int xmin, int chanMin, int step) {
    long changed = 0; double sum = 0; long n = 0;
    for (int y = 0; y < h; y += step) {
      int row = y * stride;
      for (int x = xmin; x < w; x += step) {
        int i = row + x * 3;
        int dr = Math.Abs(a[i] - b[i]);
        int dg = Math.Abs(a[i+1] - b[i+1]);
        int db = Math.Abs(a[i+2] - b[i+2]);
        sum += (dr + dg + db) / 3.0; n++;
        if (dr > chanMin || dg > chanMin || db > chanMin) changed++;
      }
    }
    double f = n == 0 ? 0.0 : (double)changed / n;
    double m = n == 0 ? 0.0 : sum / n;
    return new double[] { f, m };
  }
}
"@

$exe = $env:EXE
$dir = Split-Path $exe
$out = $env:OUT
$clip = if ($env:CLIP) { $env:CLIP } else { Join-Path $env:GITHUB_WORKSPACE "drive\clips\1-31-gulf.mp4" }
$tabs = if ($env:TABS) { $env:TABS.Split(',') } else { @('Filters','Transitions','Titles','Effects','Audio') }
$cats = if ($env:CATS) { $env:CATS.Split(',') } else { @('Color') }
$xmin = if ($env:PREVIEW_XMIN) { [int]$env:PREVIEW_XMIN } else { 200 }
$fracMin = if ($env:DIFF_FRACTION_MIN) { [double]$env:DIFF_FRACTION_MIN } else { 0.005 }
$chanMin = if ($env:DIFF_CHANNEL_MIN) { [int]$env:DIFF_CHANNEL_MIN } else { 8 }
$deadline = (Get-Date).AddMinutes($(if ($env:MAX_MINUTES) { [int]$env:MAX_MINUTES } else { 45 }))

$ledger = Join-Path $out "ledger.csv"
if (Test-Path $ledger) { Remove-Item $ledger }
"ts,tab,category,tool,diff_fraction,mean_abs,verdict,note,base_png,card_png" | Out-File $ledger -Encoding utf8

$script:shotN = 0
function Save-Shot([string]$tag) {
  $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
  $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)
  $script:shotN++
  $f = "{0:0000}-{1}.png" -f $script:shotN, ($tag -replace '[^A-Za-z0-9_-]', '_')
  $path = Join-Path $out $f
  $b.Save($path)
  $g.Dispose(); $b.Dispose()
  return $path
}

function Load-24([string]$path, [int]$w, [int]$h) {
  $src = [System.Drawing.Image]::FromFile($path)
  try {
    $bmp = New-Object System.Drawing.Bitmap $w, $h, ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.DrawImage($src, 0, 0, $w, $h)
    $g.Dispose()
    return $bmp
  } finally { $src.Dispose() }
}

function Buffer-24($bmp) {
  $rect = New-Object System.Drawing.Rectangle 0, 0, $bmp.Width, $bmp.Height
  $data = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
  try {
    $len = [Math]::Abs($data.Stride) * $bmp.Height
    $bytes = New-Object byte[] $len
    [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $bytes, 0, $len)
    return @{ bytes = $bytes; stride = [Math]::Abs($data.Stride); w = $bmp.Width; h = $bmp.Height }
  } finally { $bmp.UnlockBits($data) }
}

function Compare-Shot([string]$a, [string]$b, [int]$xmin) {
  $ia = [System.Drawing.Image]::FromFile($a)
  $w = $ia.Width; $h = $ia.Height; $ia.Dispose()
  $ba = Load-24 $a $w $h
  $bb = Load-24 $b $w $h
  try {
    $A = Buffer-24 $ba
    $B = Buffer-24 $bb
    $r = [ImgDiff]::Diff($A.bytes, $B.bytes, $A.w, $A.h, $A.stride, $xmin, $chanMin, 2)
    return @{ fraction = $r[0]; mean = $r[1] }
  } finally { $ba.Dispose(); $bb.Dispose() }
}

function Leaf([string]$path) {
  # a run that could not take one of the two shots still writes its row
  if ([string]::IsNullOrWhiteSpace($path)) { return "" }
  return (Split-Path $path -Leaf)
}

function Add-Row([string]$tab, [string]$cat, [string]$tool, $diff, [string]$verdict, [string]$note, [string]$basePng, [string]$cardPng) {
  $line = '{0},{1},{2},"{3}",{4},{5},{6},"{7}",{8},{9}' -f (Get-Date -Format s), $tab, $cat, ($tool -replace '"','""'), $diff.fraction, [Math]::Round($diff.mean, 3), $verdict, ($note -replace '"','""'), (Leaf $basePng), (Leaf $cardPng)
  $line | Out-File $ledger -Append -Encoding utf8
}

function Tab-Visible([string]$name) {
  for ($k = 0; $k -lt 8; $k++) {
    try { $e = Find $name $k } catch { return $null }
    $r = $e.Current.BoundingRectangle
    if ($r.Y -gt 55 -and $r.Y -lt 85 -and $r.X -gt 40 -and $r.X -lt 170) { return $e }
  }
  return $null
}

$p = Start-Process -FilePath $exe -WorkingDirectory $dir -PassThru -RedirectStandardError (Join-Path $out "err.txt")
$script:pid2 = $p.Id
Start-Sleep 15
Save-Shot "welcome" | Out-Null

try {
  ClickName "New project" 0
  Start-Sleep 2
  ClickEdit 0; Keys "^a"; Keys "GulfReel"
  ClickName "Create"
  Start-Sleep 6
  ClickName "Import" 0
  Start-Sleep 3
  Keys $clip
  Keys "{ENTER}"
  Start-Sleep 8
  DClick 183 172
  Start-Sleep 2
  Click 28 16
  Start-Sleep 1
  ClickName "Add selected to timeline"
  Start-Sleep 4
  Save-Shot "clip-on-timeline" | Out-Null
  Click 190 66
  Start-Sleep 2
} catch {
  "setup failed: $_" | Out-File (Join-Path $out "setup-error.txt") -Encoding utf8
}

$crashed = $false
foreach ($tab in $tabs) {
  if ($p.HasExited) { $crashed = $true; break }
  if ((Get-Date) -gt $deadline) { break }
  $e = $null
  for ($t = 0; $t -lt 10; $t++) { $e = Tab-Visible $tab; if ($e) { break }; Click 190 66; Start-Sleep 2 }
  if (-not $e) {
    Add-Row $tab "" "(tab)" (@{ fraction = 0; mean = 0 }) "fail" "tab not found" "" ""
    continue
  }
  $r = $e.Current.BoundingRectangle
  Click ([int]($r.X + $r.Width / 2)) ([int]($r.Y + $r.Height / 2))
  Start-Sleep 3
  Save-Shot "tab-$tab-base" | Out-Null

  foreach ($cat in $cats) {
    if ($p.HasExited) { $crashed = $true; break }
    if ((Get-Date) -gt $deadline) { break }
    try { ClickName $cat 0 } catch { continue }
    Start-Sleep 2
    $seen = @{}; $stale = 0
    for ($scroll = 0; $scroll -lt 40; $scroll++) {
      $cards = @(CardList)
      $new = 0
      foreach ($c in $cards) {
        $key = "$tab/$cat/$($c.Name)"
        if ($seen.ContainsKey($key)) { continue }
        $seen[$key] = 1; $new++
        if ($p.HasExited) { $crashed = $true; break }
        if ((Get-Date) -gt $deadline) { break }
        $basePng = Save-Shot "base-$tab-$cat-$($c.Name)"
        Click ([int]($c.X + 63)) ([int]($c.Y - 70))
        Start-Sleep 2
        $cardPng = Save-Shot "card-$tab-$cat-$($c.Name)"
        if ($p.HasExited) {
          Add-Row $tab $cat $c.Name (@{ fraction = 0; mean = 0 }) "fail" "app exited after click" $basePng $cardPng
          $crashed = $true; break
        }
        $d = Compare-Shot $basePng $cardPng $xmin
        $verdict = if ($d.fraction -ge $fracMin) { "pass" } else { "fail" }
        $note = if ($verdict -eq "fail") { "no visible change" } else { "" }
        Add-Row $tab $cat $c.Name $d $verdict $note $basePng $cardPng
      }
      if ($crashed) { break }
      if ($new -eq 0) { $stale++ } else { $stale = 0 }
      if ($stale -ge 4) { break }
      Wheel 183 300 2
    }
    if ($crashed) { break }
  }
  if ($crashed) { break }
}

if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }

# summary
$rows = @()
if (Test-Path $ledger) {
  $rows = @(Import-Csv $ledger | Where-Object { $_.tool -ne '(tab)' })
}
$byTab = @{}
foreach ($r in $rows) {
  if (-not $byTab.ContainsKey($r.tab)) { $byTab[$r.tab] = @{ pass = 0; fail = 0 } }
  if ($r.verdict -eq 'pass') { $byTab[$r.tab].pass++ } else { $byTab[$r.tab].fail++ }
}
$summary = [pscustomobject]@{
  generated_at   = (Get-Date -Format s)
  exe            = $exe
  clip           = $clip
  tabs           = $tabs
  tools_tried    = $rows.Count
  tools_pass     = @($rows | Where-Object { $_.verdict -eq 'pass' }).Count
  tools_fail     = @($rows | Where-Object { $_.verdict -eq 'fail' }).Count
  crashed        = $crashed
  per_tab        = $byTab
  threshold      = @{ fraction_min = $fracMin; channel_min = $chanMin; preview_xmin = $xmin }
}
$summary | ConvertTo-Json -Depth 5 | Out-File (Join-Path $out "summary.json") -Encoding utf8
$summary | ConvertTo-Json -Depth 5
