# Compila FerroPlay y genera su instalador en dist/. Necesita Inno Setup 6.
param([string]$Iscc)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $Iscc) {
    $Iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6", "${env:ProgramFiles(x86)}\Inno Setup 6", "$env:ProgramFiles\Inno Setup 6" |
        ForEach-Object { Join-Path $_ 'ISCC.exe' } | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $Iscc) { throw 'No se encuentra Inno Setup 6. Instálalo desde https://jrsoftware.org o indica -Iscc.' }
}
Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'La compilación ha fallado.' }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
    $binaries = (Resolve-Path (Join-Path $target 'release')).Path
    if (-not (Test-Path "$binaries\libmpv-2.dll")) { throw 'Falta libmpv-2.dll: ejecuta scripts\get-libmpv.ps1.' }
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    & $Iscc /Qp "/DVersion=$version" "/DBinaries=$binaries" installer\ferroplay.iss
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup no ha podido crear el instalador.' }
    Write-Output "Listo: dist\FerroPlay-$version-instalador.exe"
} finally {
    Pop-Location
}