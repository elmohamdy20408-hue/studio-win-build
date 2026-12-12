param([string]$App,[string]$Project,[string]$Out,[string]$Mode)
$ErrorActionPreference = 'Stop'
$groups = & whoami.exe /groups /fo csv /nh
$sid = [regex]::Match(($groups -join "`n"), 'S-1-16-\d+').Value
"Desktop launch integrity SID: $sid" | Set-Content (Join-Path $Out 'gui-integrity.txt')
if ($sid -notin @('S-1-16-8192', 'S-1-16-8448')) { throw "Expected an ordinary desktop process, got $sid" }
if ($Mode -eq 'lavapipe') {
  $env:VK_DRIVER_FILES = Join-Path (Split-Path $App) 'cpu-vulkan\lvp_icd.x86_64.json'
  $env:VK_LOADER_DEBUG = 'error,warn,driver'
}
if ($Mode -eq 'warp-budget') { $env:CONCAT_GPU_BUDGET = 'off' }
$proc = Start-Process -FilePath $App -ArgumentList '--project', ('"'+$Project+'"') -PassThru -RedirectStandardOutput (Join-Path $Out 'stdout.txt') -RedirectStandardError (Join-Path $Out 'stderr.txt')
$proc.Id | Set-Content (Join-Path $Out 'gui-process.txt')
