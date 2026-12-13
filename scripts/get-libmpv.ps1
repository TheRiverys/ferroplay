# Descarga la compilación LGPL de libmpv para Windows x64, comprueba su SHA-256 y la deja en vendor/.
param(
    [string]$Url = 'https://github.com/zhongfly/mpv-winbuild/releases/download/2026-12-12-55de5f1627/mpv-dev-lgpl-x86_64-20261212-git-55de5f1627.7z',
    [string]$Sha256 = '2728062565f661c024bf33af574ba9cd4db8f4eefc8c64ddb75e440dc7ee8b76'
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$vendor = Join-Path $PSScriptRoot '..\vendor'
$archive = Join-Path $env:TEMP "libmpv-$([guid]::NewGuid()).7z"
New-Item -ItemType Directory -Force $vendor | Out-Null
try {
    Invoke-WebRequest $Url -OutFile $archive -UseBasicParsing
    $hash = (Get-FileHash $archive -Algorithm SHA256).Hash
    if ($hash -ne $Sha256) { throw "El SHA-256 no coincide: $hash" }
    # El tar incluido en Windows 11 sabe leer archivos 7z.
    & "$env:SystemRoot\System32\tar.exe" -xf $archive -C $vendor libmpv-2.dll
    if ($LASTEXITCODE -ne 0) { throw 'No se pudo extraer libmpv-2.dll' }
    Write-Output 'libmpv-2.dll lista en vendor/'
} finally {
    Remove-Item $archive -ErrorAction SilentlyContinue
}
