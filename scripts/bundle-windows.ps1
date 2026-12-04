# Build fixgibberish.exe and a per-user installer (needs Inno Setup's iscc on
# PATH or in its default location; GitHub's windows runners include it).
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"' | Select-Object -First 1).Matches.Groups[1].Value
$dist = 'dist\windows'
New-Item -ItemType Directory -Force $dist | Out-Null

cargo build --release -p fixgibberish
Copy-Item target\release\fixgibberish.exe, LICENSE.md, THIRD_PARTY_LICENSES.md $dist -Force
Copy-Item packaging\README-Windows.txt "$dist\README.txt" -Force
cargo run -q --release -p fixgibberish --example gen_icon -- "$dist\fixgibberish.ico"

$iscc = (Get-Command iscc -ErrorAction SilentlyContinue).Source
if (-not $iscc) { $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" }
if (-not (Test-Path $iscc)) {
    choco install innosetup -y --no-progress | Out-Null
    $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
}
& $iscc "/DAppVersion=$version" "/DSourceDir=$((Resolve-Path $dist).Path)" packaging\windows\fixgibberish.iss
if ($LASTEXITCODE -ne 0) { throw "iscc failed" }
Write-Host "Built $dist\FixGibberish-Windows-Setup.exe"
