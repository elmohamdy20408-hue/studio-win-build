param([Parameter(Mandatory=$true)][string]$Stage)
$ErrorActionPreference = 'Stop'
$stagePath = (Resolve-Path $Stage).Path
$work = Join-Path $env:RUNNER_TEMP 'studio-cpu-vulkan'
New-Item -ItemType Directory -Force $work | Out-Null
function Fetch([string]$Url,[string]$Name,[string]$Hash) {
  $dest = Join-Path $work $Name
  curl.exe --fail --silent --show-error --location --retry 2 --max-time 180 --output $dest $Url
  if ($LASTEXITCODE -ne 0 -or (Get-FileHash $dest -Algorithm SHA256).Hash -ne $Hash) { throw "Download or SHA-256 failed: $Name" }
  return $dest
}
function Native([scriptblock]$Command) {
  & $Command
  if ($LASTEXITCODE -ne 0) { throw "CPU Vulkan build command exited ${LASTEXITCODE}: $Command" }
}
$tag = 'vulkan-sdk-1.4.363.0'
$headers = Fetch "https://codeload.github.com/KhronosGroup/Vulkan-Headers/tar.gz/refs/tags/$tag" headers.tar.gz '4a078be12bef21cfebc09d878b77a63cff9d68f899254a0b00d0e37ef73e7f7e'
$loader = Fetch "https://codeload.github.com/KhronosGroup/Vulkan-Loader/tar.gz/refs/tags/$tag" loader.tar.gz '941eff558fc74f248745fb7df367640cf89a8457f216dae498a74ae14b6ba6f7'
$mesa = Fetch 'https://github.com/mmozeiko/build-mesa/releases/download/26.3.2/mesa-lavapipe-x64-26.3.2.7z' mesa.7z '2fc7f2f952d981b34284b6531765e18d242aad3f9053d6742cf59ab7d3c5466b'
$mesaSource = Fetch 'https://archive.mesa3d.org/mesa-26.3.2.tar.xz' mesa-source.tar.xz 'a517285df253e605b5f5cb3ed600c2b2d44540e32ce46aa118d244bec89b103d'
$llvmNotice = Fetch 'https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-23.1.7/llvm/LICENSE.TXT' llvm-license.txt '8d85c1057d742e597985c7d4e6320b015a9139385cff4cbae06ffc0ebe89afee'
Native { tar.exe -xf $headers -C $work }
Native { tar.exe -xf $loader -C $work }
$prefix = Join-Path $work 'installed'
$hsrc = Join-Path $work "Vulkan-Headers-$tag"
$lsrc = Join-Path $work "Vulkan-Loader-$tag"
$hbuild = Join-Path $work 'headers-build'
$lbuild = Join-Path $work 'loader-build'
Native { cmake -S $hsrc -B $hbuild -A x64 -DBUILD_TESTS=OFF "-DCMAKE_INSTALL_PREFIX=$prefix" }
Native { cmake --build $hbuild --config Release --target INSTALL --parallel 4 }
Native { cmake -S $lsrc -B $lbuild -A x64 -DBUILD_TESTS=OFF "-DCMAKE_PREFIX_PATH=$prefix" }
Native { cmake --build $lbuild --config Release --parallel 4 }
$dll = @(Get-ChildItem $lbuild -File -Recurse -Filter vulkan-1.dll)
if ($dll.Count -ne 1) { throw "Expected exactly one built Vulkan loader, found $($dll.Count)" }
Copy-Item $dll[0].FullName $stagePath
$cpu = Join-Path $stagePath 'cpu-vulkan'
New-Item -ItemType Directory -Force $cpu | Out-Null
Native { & 'C:\Program Files\7-Zip\7z.exe' e -y "-o$cpu" $mesa }
$license = tar.exe -xOf $mesaSource 'mesa-26.3.2/docs/license.rst'
if ($LASTEXITCODE -ne 0 -or -not $license) { throw 'Missing Mesa license text' }
$license | Set-Content -Encoding utf8 (Join-Path $cpu 'Mesa-LICENSE.txt')
Copy-Item $llvmNotice (Join-Path $cpu 'LLVM-LICENSE.txt')
Copy-Item (Join-Path $lsrc 'LICENSE.txt') (Join-Path $cpu 'Khronos-Vulkan-Loader-LICENSE.txt')
if (-not (Test-Path "$cpu\lvp_icd.x86_64.json") -or -not (Test-Path "$cpu\vulkan_lvp.dll")) { throw 'Software Vulkan driver is incomplete' }
Write-Host 'Staged the pinned Vulkan loader and Mesa llvmpipe Vulkan driver'
