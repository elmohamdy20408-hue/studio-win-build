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
Click 400 640
Start-Sleep 2
Shot "clip-selected"; Dump "clip-selected"
ClickName "Adjust"
Start-Sleep 2
Shot "adjust-tab"; Dump "adjust-tab"
Click 906 289
Keys "^a"; Keys "-100"; Keys "{ENTER}"
Start-Sleep 3
Shot "colour-saturation-minus100"
Click 900 426
Keys "^a"; Keys "40"; Keys "{ENTER}"
Start-Sleep 3
Shot "colour-applied"; Dump "colour-applied"
ClickName "Export" 0
Start-Sleep 3
Shot "export-dialog"; Dump "export-dialog"
Click 848 663
Start-Sleep 5
Shot "export-running"; Dump "export-running"
function Rendering { try { $null = Find "Rendering video"; $true } catch { $false } }
$t0 = Get-Date
for ($i=0; $i -lt 130; $i++) {
  Start-Sleep 10
  if ($i % 18 -eq 8) { Shot "export-progress" }
  if ($i -gt 6 -and -not (Rendering)) { "render finished after $([int]((Get-Date)-$t0).TotalSeconds) s"; break }
}
Start-Sleep 5
Shot "export-finished"; Dump "export-finished"
Start-Sleep 4
Get-ChildItem "$env:USERPROFILE\Desktop" -Recurse -ErrorAction SilentlyContinue | Select-Object FullName,Length | Out-File (Join-Path $env:OUT "files.txt")
Get-ChildItem "$env:USERPROFILE" -Recurse -Include *.mp4 -ErrorAction SilentlyContinue | ForEach-Object { "found $($_.FullName) $($_.Length)"; if ($_.FullName -notmatch 'drive.clips') { Copy-Item $_.FullName (Join-Path $env:OUT "exported.mp4") -Force } }
if ($p.HasExited) { "app exited: $($p.ExitCode)" } else { Stop-Process -Id $p.Id -Force }
