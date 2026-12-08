# Build SpaceAnalysis.exe (portable single-file Windows executable)
$ErrorActionPreference = "Stop"

$rustupBin = "$env:USERPROFILE\.cargo\bin"
$toolchainBin = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin"
$selfContainedLib = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\lib\self-contained"

$env:PATH = "$rustupBin;$toolchainBin;" + $env:PATH

# Ensure libunwind.a alias exists for gnullvm target
New-Item -ItemType Directory -Force -Path "target\gnullvm_libs" | Out-Null
Copy-Item "$selfContainedLib\libgcc_eh.a" "target\gnullvm_libs\libunwind.a" -Force

# Regenerate icon if missing
if (!(Test-Path "assets\app.ico")) {
    python assets\make_icon.py
}

Write-Host "Building SpaceAnalysis (release)..."
cargo build --release --target x86_64-pc-windows-gnullvm
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Copy-Item "target\x86_64-pc-windows-gnullvm\release\space_analysis.exe" "SpaceAnalysis.exe" -Force
python assets\embed_ico.py "SpaceAnalysis.exe" "assets\app.ico"

Write-Host "Done! Output: SpaceAnalysis.exe"
