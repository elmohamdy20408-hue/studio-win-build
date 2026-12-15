$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class AutoEditWindow {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int command);
}
"@
function Capture($path) {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = [System.Drawing.Bitmap]::new($bounds.Width, $bounds.Height)
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    $g.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $g.Dispose()
    $bitmap.Save($path)
    return $bitmap
}
$proc = Start-Process -FilePath "$env:STUDIO_INSTALLED\concat.exe" -ArgumentList '--software' -PassThru -RedirectStandardOutput out\stdout.txt -RedirectStandardError out\stderr.txt
try {
    $deadline = (Get-Date).AddSeconds(75)
    do {
        Start-Sleep -Milliseconds 500
        $proc.Refresh()
        if ($proc.HasExited) { throw 'The installed app exited' }
    } until ($proc.MainWindowHandle -ne 0 -or (Get-Date) -gt $deadline)
    if ($proc.MainWindowHandle -eq 0) { throw 'The installed app did not open' }
    [AutoEditWindow]::ShowWindow($proc.MainWindowHandle, 3) | Out-Null
    [AutoEditWindow]::SetForegroundWindow($proc.MainWindowHandle) | Out-Null
    Start-Sleep -Seconds 4
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    $bitmap = Capture "$PWD\out\01-auto-button.png"
    $xs = [System.Collections.Generic.List[int]]::new()
    $y = 23
    for ($x = [int]($bitmap.Width * 0.62); $x -lt $bitmap.Width - 70; $x++) {
        $c = $bitmap.GetPixel($x, $y)
        if ($c.R -gt 195 -and $c.G -lt 138 -and $c.B -lt 138 -and $c.R -gt ($c.G + 75)) { $xs.Add($x) }
    }
    $bitmap.Dispose()
    if ($xs.Count -lt 22) { throw 'Automatic Edit was not visible in the title bar' }
    $cx = $xs[0] + 12
    [AutoEditWindow]::SetCursorPos($cx, $y) | Out-Null
    [AutoEditWindow]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 75
    [AutoEditWindow]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Seconds 4
    (Capture "$PWD\out\02-file-dialog.png").Dispose()
    [System.Windows.Forms.SendKeys]::SendWait('%n')
    Set-Clipboard -Value $env:RAW
    [System.Windows.Forms.SendKeys]::SendWait('^v')
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    $deadline = (Get-Date).AddMinutes(30)
    $folder = Join-Path (Split-Path $env:RAW) 'real-take - Auto Edit 1'
    $result = Join-Path $folder 'report.json'
    while (-not (Test-Path $result)) {
        if ($proc.HasExited -or (Get-Date) -gt $deadline) { throw 'Button did not yield a report' }
        Start-Sleep -Seconds 1
    }
    (Capture "$PWD\out\03-auto-result.png").Dispose()
    $report = Get-Content $result -Raw | ConvertFrom-Json
    if ($report.captions -lt 1 -or $report.stepSeconds.PSObject.Properties.Name.Count -ne 5) { throw 'Result lacks captions or step timings' }
    Copy-Item $result out\report.json
    $film = Join-Path $folder "film.mp4"
    [System.IO.File]::Copy($film, (Join-Path $PWD "out\film.mp4"))
    & "$env:STUDIO_INSTALLED\ffprobe.exe" -v error -show_entries format=duration:stream=codec_type,codec_name,width,height -of json out\film.mp4 | Set-Content out\film-probe.json
} finally {
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id; $proc.WaitForExit() }
}
