# Build aplikasi, lalu installer yang membungkusnya. Hasil di folder dist/.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist, "$dist\translate" | Out-Null

cargo build --release --locked -p allinmarkdown -p aim-core
if ($LASTEXITCODE) { throw 'build aplikasi gagal' }
foreach ($f in 'AllInMarkdown.exe', 'allinmd-cli.exe') { Copy-Item "$target\release\$f" $dist -Force }
Copy-Item "$root\translate\*.json" "$dist\translate" -Force

$env:AIM_PAYLOAD_DIR = $dist
cargo build --release --locked -p allinmarkdown-setup
if ($LASTEXITCODE) { throw 'build installer gagal' }
Copy-Item "$target\release\AllInMarkdown-Setup.exe" $dist -Force

$sum = foreach ($f in 'AllInMarkdown-Setup.exe', 'AllInMarkdown.exe', 'allinmd-cli.exe') {
    (Get-FileHash "$dist\$f" -Algorithm SHA256).Hash.ToLower() + "  $f"
}
[IO.File]::WriteAllText("$dist\SHA256SUMS.txt", ($sum -join "`n") + "`n")
$sum
