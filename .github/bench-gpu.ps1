# Export the same clip through the graphics card and through the CPU pool,
# and collect everything a comparison needs. Nothing is installed: this runs
# from the folder it was unpacked into and writes only into its own folder.
#
#   powershell -ExecutionPolicy Bypass -File .\bench-gpu.ps1
#   powershell -ExecutionPolicy Bypass -File .\bench-gpu.ps1 -Clip D:\take.mp4 -Seconds 45
param(
  [string]$Clip = (Join-Path $PSScriptRoot 'sample.mp4'),
  [int]$Seconds = 45
)
# Native programs write their log to stderr; Stop would turn that into a
# terminating error on Windows PowerShell 5.1, so the exit code is checked.
$ErrorActionPreference = 'Continue'
$here = $PSScriptRoot
$out = Join-Path $here 'gpu-bench-results'
Remove-Item $out -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
$env:CONCAT_CPU_DRAW_WORKERS = 'auto'

"Machine: $env:COMPUTERNAME, $(Get-Date -Format o)" | Tee-Object -FilePath "$out\results.txt"
Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion, AdapterRAM | Format-List | Out-String | Add-Content "$out\results.txt"
Get-CimInstance Win32_Processor | Select-Object Name, NumberOfCores, NumberOfLogicalProcessors | Format-List | Out-String | Add-Content "$out\results.txt"
Get-CimInstance Win32_ComputerSystem | Select-Object @{n='TotalRamGB';e={[math]::Round($_.TotalPhysicalMemory/1GB,1)}} | Format-List | Out-String | Add-Content "$out\results.txt"

"Exporting $Clip for $Seconds seconds twice..." | Tee-Object -Append "$out\results.txt"
& "$here\windows_export_qa.exe" $Clip $out $Seconds 2>&1 | Tee-Object -FilePath "$out\run.log" -Append
if ($LASTEXITCODE -ne 0) {
  'The export failed; run.log says where.' | Tee-Object -Append "$out\results.txt"
  Compress-Archive -Path "$out\*" -DestinationPath "$here\gpu-bench-results.zip" -Force
  exit 1
}
Get-Content "$out\run.log" | Where-Object { $_ -like 'MODE *' } | Add-Content "$out\results.txt"
if (Select-String -Path "$out\run.log" -SimpleMatch 'MODE gpu ADAPTER' | Select-String -SimpleMatch ' Cpu ') {
  'No graphics card was opened: the gpu line measured the software rasteriser.' | Tee-Object -Append "$out\results.txt"
}

foreach ($mode in @('gpu', 'cpu')) {
  if (-not (Test-Path "$out\$mode.mp4")) { continue }
  & "$here\ffprobe.exe" -v error -show_entries stream=codec_type,codec_name,width,height,avg_frame_rate -show_entries format=duration,size -of json "$out\$mode.mp4" |
    Set-Content "$out\$mode-probe.json"
  & "$here\ffmpeg.exe" -v error -y -ss 5 -i "$out\$mode.mp4" -frames:v 1 "$out\$mode-frame.png"
}
if ((Test-Path "$out\gpu.mp4") -and (Test-Path "$out\cpu.mp4")) {
  & "$here\ffmpeg.exe" -v error -i "$out\gpu.mp4" -i "$out\cpu.mp4" -lavfi psnr -f null - 2>&1 |
    Set-Content "$out\psnr.txt"
  Get-Content "$out\psnr.txt" | Add-Content "$out\results.txt"
} else {
  'No gpu.mp4 beside cpu.mp4: the graphics-card run did not happen on this machine.' | Add-Content "$out\results.txt"
}

Compress-Archive -Path "$out\*" -DestinationPath "$here\gpu-bench-results.zip" -Force
"Done. Send gpu-bench-results.zip back: $here\gpu-bench-results.zip" | Tee-Object -Append "$out\results.txt"
