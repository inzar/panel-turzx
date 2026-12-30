# Compila panel-turzx.exe para repartirlo y lo deja en panel-turzx-windows-x64.zip, sin rutas del PC donde se compila.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location "$PSScriptRoot\.."
$salida = "$PWD\target\reparto"
$cargo = $env:CARGO_HOME ?? "$env:USERPROFILE\.cargo"

$env:CARGO_TARGET_DIR = "$PWD\target\limpio"
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static' # no necesita instalar Visual C++
    "--remap-path-prefix=$env:USERPROFILE=home"
    "--remap-path-prefix=$PWD=panel-turzx"
    "--remap-path-prefix=$cargo=cargo" # si coinciden varias, manda la última
) -join [char]0x1f
cargo build --release --locked --bin panel-turzx
$exe = "$env:CARGO_TARGET_DIR\release\panel-turzx.exe"

$bytes = [IO.File]::ReadAllBytes($exe)
foreach ($codigo in [Text.Encoding]::Latin1, [Text.Encoding]::Unicode) {
    if ($codigo.GetString($bytes) -match '[A-Za-z]:[\\/]Users[\\/]') { throw 'El .exe lleva dentro una ruta de usuario' }
}

$usados = cargo tree --locked -e normal --prefix none --format '{p}' --target x86_64-pc-windows-msvc |
    ForEach-Object { ($_ -split ' ')[0, 1] -join ' ' } | Sort-Object -Unique
$licencias = 'Bibliotecas incluidas en panel-turzx.exe / Libraries included in panel-turzx.exe', ''
foreach ($p in (cargo metadata --locked --format-version 1 | ConvertFrom-Json).packages | Sort-Object name) {
    if (!$p.source -or "$($p.name) v$($p.version)" -notin $usados) { continue }
    $licencias += ('=' * 78), "$($p.name) $($p.version) - $($p.license)", "$($p.authors -join ', ')", "$($p.repository)", ''
    $textos = Get-ChildItem (Split-Path $p.manifest_path) -File | Where-Object Name -Match '^(licen[cs]e|copying|notice|unlicense)'
    if (!$textos) { Write-Host "Sin texto de licencia: $($p.name)" }
    $licencias += $textos | ForEach-Object { Get-Content $_ -Raw }
}

New-Item -ItemType Directory -Force $salida | Out-Null
$licencias | Set-Content "$salida\LICENCIAS-TERCEROS.txt"
Copy-Item $exe, LICENSE $salida
Copy-Item .github\version.md "$salida\LEEME-README.txt"
Compress-Archive "$salida\*" panel-turzx-windows-x64.zip -Force
Get-FileHash panel-turzx-windows-x64.zip | Format-List Hash
