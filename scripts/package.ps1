param([string]$Wix = 'wix', [string]$Extension = 'WixToolset.UI.wixext')
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$version = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
New-Item -ItemType Directory -Force -Path dist,target\portable\docs | Out-Null
# Keep local checkout and Cargo registry paths out of release panic messages.
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $flags = if ($oldFlags) { $oldFlags.Split([char]31) } else { $env:RUSTFLAGS -split '\s+' }
    $flags = @($flags | Where-Object { $_ }) + @("--remap-path-prefix=$PWD=glint", "--remap-path-prefix=$env:USERPROFILE=home")
    if ($env:CARGO_HOME) { $flags += "--remap-path-prefix=$env:CARGO_HOME=cargo" }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    cargo build --locked --release --bins
    if ($LASTEXITCODE) { throw 'Cargo build failed' }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
}
$icon = Get-ChildItem -Path target/release/build -Filter Glint.ico -Recurse -File | Sort-Object LastWriteTime -Descending | Select-Object -First 1
Copy-Item -LiteralPath $icon.FullName -Destination target/Glint.ico -Force
Copy-Item -LiteralPath target/release/glint.exe -Destination dist/Glint.exe -Force
Copy-Item -LiteralPath target/release/Glint-Settings.exe -Destination dist/Glint-Settings.exe -Force
$helpFiles = 'docs/Island-Progress.png','docs/Island-Activity.png','docs/Notch-Bridge.png','docs/Island-Sync.png','docs/Island-Connected.png','docs/Island-Link.png'
Copy-Item -LiteralPath $helpFiles -Destination target/portable/docs -Force
Compress-Archive -LiteralPath dist/Glint.exe,dist/Glint-Settings.exe,Quickstart.md,API.md,DISCORD.md,LICENSE,target/portable/docs -DestinationPath dist/Glint-Portable-x64.zip -Force
& $Wix build scripts/Glint.wxs -ext $Extension -arch x64 -d "Version=$version" -out dist/Glint-Setup-x64.msi
if ($LASTEXITCODE) { throw 'Installer build failed' }
Get-FileHash -Algorithm SHA256 -LiteralPath dist/Glint.exe,dist/Glint-Settings.exe,dist/Glint-Portable-x64.zip,dist/Glint-Setup-x64.msi | ForEach-Object { "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))" } | Set-Content -Encoding ascii dist/SHA256SUMS.txt
