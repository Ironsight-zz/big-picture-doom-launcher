# Builds the portable Windows x64 zip (exe + SDL2 dlls + font).
$ErrorActionPreference = "Stop"
$Root = Split-Path (Split-Path $PSScriptRoot)
$Libs = Join-Path $Root "libs"
$env:RUSTFLAGS = "-L $Libs"
Push-Location $Root
$prevEAP = $ErrorActionPreference; $ErrorActionPreference = "Continue"
$out = cargo build --release 2>&1 | Out-String
$ErrorActionPreference = $prevEAP
if ($LASTEXITCODE -ne 0) { Write-Host $out; exit 1 }
Pop-Location
$D = Join-Path $Root "dist\bpdl-win64"
New-Item -ItemType Directory -Force $D | Out-Null
Copy-Item (Join-Path $Root "target\release\bpdl.exe") $D -Force
Copy-Item (Join-Path $Libs "SDL2.dll") $D -Force
Copy-Item (Join-Path $Libs "SDL2_ttf.dll") $D -Force
Copy-Item (Join-Path $Root "font.ttf") $D -Force
Set-Content (Join-Path $D "README.txt") "Big Picture Doom Launcher - portable Windows x64`r`nExtract anywhere and run bpdl.exe.`r`nbpdl.cfg is saved next to the exe.`r`n`r`nFont: DooM - https://www.dafont.com/doom.font (free for personal use)`r`n"
$Zip = Join-Path $Root "dist\bpdl-win64.zip"
if (Test-Path $Zip) { Remove-Item $Zip -Force }
Compress-Archive -Path $D -DestinationPath $Zip
"ZIP: $Zip ({0:N1} MB)" -f ((Get-Item $Zip).Length / 1MB)

# Builds the Windows x64 MSI installer (WiX toolset in tools/).
Push-Location $Root
& (Join-Path $Root "tools\candle.exe") -arch x64 -o "dist\bpdl-win64.wixobj" "packaging\windows\msi\bpdl.wxs"
if ($LASTEXITCODE -ne 0) { Pop-Location; exit $LASTEXITCODE }
& (Join-Path $Root "tools\light.exe") -o "dist\bpdl-win64.msi" "dist\bpdl-win64.wixobj"
if ($LASTEXITCODE -ne 0) { Pop-Location; exit $LASTEXITCODE }
Pop-Location
"MSI: dist\bpdl-win64.msi ({0:N1} MB)" -f ((Get-Item (Join-Path $Root "dist\bpdl-win64.msi")).Length / 1MB)
