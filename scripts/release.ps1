# Builds the files for a GitHub release into target\release-files. Publishes nothing.
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."

node scripts\licences.mjs
if ($LASTEXITCODE) { throw 'The licence notices could not be made.' }

# Rust writes source paths into the app, and they hold the user name. The last match wins.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=home"
    "--remap-path-prefix=$env:USERPROFILE\.cargo=cargo"
    "--remap-path-prefix=$PWD=."
) -join [char]0x1f
try { npm run tauri build } finally { Remove-Item Env:CARGO_ENCODED_RUSTFLAGS }
if ($LASTEXITCODE) { throw 'The build failed.' }

$version = (Get-Content src-tauri\tauri.conf.json -Raw | ConvertFrom-Json).version
Push-Location src-tauri
$built = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory + '\release'
Pop-Location
$out = "$PWD\target\release-files"
New-Item -ItemType Directory -Force $out | Out-Null
Get-ChildItem $out | Remove-Item
Copy-Item "$built\qk100-configurator.exe" "$out\qk100-configurator-$version.exe"
Copy-Item "$built\bundle\nsis\QK100 Configurator_${version}_x64-setup.exe" "$out\qk100-configurator-$version-setup.exe"
Copy-Item THIRD-PARTY-LICENSES.txt $out

foreach ($file in Get-ChildItem $out) {
    # Without the zero bytes, 16-bit text is found too.
    $text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($file)).Replace("`0", '')
    if ($text.Contains($env:USERNAME, 'OrdinalIgnoreCase')) { throw "$($file.Name) holds your user name. Do not share it." }
}

$sums = Get-ChildItem $out -Filter *.exe | ForEach-Object { "$((Get-FileHash $_).Hash.ToLower())  $($_.Name)" }
Set-Content "$out\SHA256SUMS.txt" $sums
Get-ChildItem $out | Format-Table Name, Length
$sums
