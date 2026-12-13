# Publica en GitHub la versión indicada en Cargo.toml. Las copias instaladas la reciben en un día.
# Necesita GitHub CLI con la sesión iniciada, Inno Setup 6 y los cambios ya subidos.
param(
    [Parameter(Mandatory)][string]$Notas,
    [string]$Iscc
)
$ErrorActionPreference = 'Stop'
$repo = 'TheRiverys/ferroplay'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Notas = (Resolve-Path $Notas).Path
Push-Location $root
try {
    if (git status --porcelain) { throw 'Hay cambios sin guardar en un commit.' }
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    $commit = git rev-parse HEAD
    git fetch --quiet origin
    if (-not (git branch --remotes --contains $commit)) { throw 'Sube antes este commit a GitHub.' }
    if (git ls-remote --tags origin "v$version") { throw "La versión $version ya está publicada: cambia la de Cargo.toml." }

    # En modo de depuración: la versión final solo busca libmpv-2.dll en su propia carpeta.
    cargo test
    if ($LASTEXITCODE -ne 0) { throw 'Las pruebas han fallado.' }
    & "$PSScriptRoot\make-installer.ps1" -Iscc $Iscc
    # La compilación no debe haber cambiado nada, por ejemplo Cargo.lock.
    if (git status --porcelain) { throw 'La compilación ha modificado archivos del repositorio.' }

    $installer = "dist\FerroPlay-$version-instalador.exe"
    gh release create "v$version" $installer --repo $repo --target $commit --title "FerroPlay $version" --notes-file $Notas
    if ($LASTEXITCODE -ne 0) { throw 'GitHub no ha aceptado la publicación.' }

    # Lo mismo que leerán las copias instaladas.
    $release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest" -Headers @{ 'User-Agent' = 'FerroPlay' }
    $hash = (Get-FileHash $installer -Algorithm SHA256).Hash
    if ($release.tag_name -ne "v$version" -or $release.assets.digest -ne "sha256:$hash") {
        throw 'La versión publicada no coincide con el instalador local: revísala en GitHub.'
    }
    Write-Output "Publicada: $($release.html_url)"
} finally {
    Pop-Location
}
