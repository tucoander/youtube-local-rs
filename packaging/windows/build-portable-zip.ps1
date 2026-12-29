#requires -Version 5.1
<#
.SYNOPSIS
    Monta o pacote portátil do YouTube Local para Windows x64:
    youtube-local-<versao>-windows-x64.zip com o executável, os runtimes
    embutidos (yt-dlp, ffmpeg, deno, mpv-2.dll) e portable.txt.

.DESCRIPTION
    Rode em Windows x64 com Rust (https://rustup.rs) e PowerShell 5.1+.
    O script compila a release (cargo build --release), baixa os runtimes das
    fontes oficiais (com cache em packaging\.cache\windows) e gera o .zip em
    packaging\out. A extração do pacote 7z do mpv usa 7z.exe ou tar.exe
    (bsdtar, presente no Windows 10 1803+).

.PARAMETER OutputDir
    Pasta de saída (padrão: packaging\out).

.PARAMETER CacheDir
    Pasta de cache dos downloads (padrão: packaging\.cache\windows).

.PARAMETER SkipBuild
    Não roda o cargo build; usa target\release\youtube-local.exe existente.
#>
[CmdletBinding()]
param(
    [string]$OutputDir = "",
    [string]$CacheDir = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$Packaging = Split-Path -Parent $ScriptDir
$Root = Split-Path -Parent $Packaging
if (-not $OutputDir) { $OutputDir = Join-Path $Packaging "out" }
if (-not $CacheDir) { $CacheDir = Join-Path $Packaging ".cache\windows" }

New-Item -ItemType Directory -Force -Path $OutputDir, $CacheDir | Out-Null

$VersionLine = Select-String -Path (Join-Path $Root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $VersionLine) { throw "não foi possível ler a versão em Cargo.toml" }
$Version = $VersionLine.Matches[0].Groups[1].Value
$StageName = "youtube-local-$Version-windows-x64"
$Stage = Join-Path $OutputDir $StageName
$RuntimeBin = Join-Path $Stage "runtime\bin"
$ZipPath = Join-Path $OutputDir "$StageName.zip"

function Get-File {
    param([string]$Url, [string]$Dest, [string]$Label = "")
    if ((Test-Path $Dest) -and ((Get-Item $Dest).Length -gt 0)) { return }
    if ($Label) { Write-Host "baixando $Label" } else { Write-Host "baixando $Url" }
    $tmp = "$Dest.part"
    Invoke-WebRequest -Uri $Url -OutFile $tmp -UseBasicParsing
    Move-Item -Force $tmp $Dest
}

function Get-GitHubReleaseAssets {
    param([string]$Repo, [string]$Tag = "latest")
    $headers = @{ "User-Agent" = "youtube-local-packager"; "Accept" = "application/vnd.github+json" }
    if ($env:GITHUB_TOKEN) { $headers["Authorization"] = "Bearer $($env:GITHUB_TOKEN)" }
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/$Tag" -Headers $headers
    return $release.assets
}

function Find-LibmpvDll {
    param([string]$Dir)
    return Get-ChildItem -Path $Dir -Recurse -File |
        Where-Object { $_.Name -ieq "mpv-2.dll" -or $_.Name -ieq "libmpv-2.dll" } |
        Select-Object -First 1
}

# ---------------------------------------------------------------------------
# 1. Executável
# ---------------------------------------------------------------------------
if (-not $SkipBuild) {
    Write-Host "== compilando release"
    & cargo build --release --manifest-path (Join-Path $Root "Cargo.toml")
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release falhou" }
}
$Exe = Join-Path $Root "target\release\youtube-local.exe"
if (-not (Test-Path $Exe)) { throw "executável não encontrado: $Exe" }

# ---------------------------------------------------------------------------
# 2. yt-dlp.exe
# ---------------------------------------------------------------------------
$YtDlp = Join-Path $CacheDir "yt-dlp.exe"
Get-File -Url "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" -Dest $YtDlp

# ---------------------------------------------------------------------------
# 3. ffmpeg.exe (build essentials do gyan.dev)
# ---------------------------------------------------------------------------
$FFmpegExe = Join-Path $CacheDir "ffmpeg.exe"
if (-not (Test-Path $FFmpegExe)) {
    $FFmpegZip = Join-Path $CacheDir "ffmpeg-release-essentials.zip"
    Get-File -Url "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip" -Dest $FFmpegZip
    $Extract = Join-Path $CacheDir "ffmpeg-extract"
    if (Test-Path $Extract) { Remove-Item -Recurse -Force $Extract }
    Expand-Archive -Path $FFmpegZip -DestinationPath $Extract -Force
    $Found = Get-ChildItem -Path $Extract -Recurse -File -Filter "ffmpeg.exe" | Select-Object -First 1
    if (-not $Found) { throw "ffmpeg.exe não encontrado dentro do zip" }
    Copy-Item $Found.FullName $FFmpegExe -Force
}

# ---------------------------------------------------------------------------
# 4. deno.exe
# ---------------------------------------------------------------------------
$DenoExe = Join-Path $CacheDir "deno.exe"
if (-not (Test-Path $DenoExe)) {
    $DenoZip = Join-Path $CacheDir "deno-windows.zip"
    Get-File -Url "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip" -Dest $DenoZip
    $Extract = Join-Path $CacheDir "deno-extract"
    if (Test-Path $Extract) { Remove-Item -Recurse -Force $Extract }
    Expand-Archive -Path $DenoZip -DestinationPath $Extract -Force
    $Found = Get-ChildItem -Path $Extract -Recurse -File -Filter "deno.exe" | Select-Object -First 1
    if (-not $Found) { throw "deno.exe não encontrado dentro do zip" }
    Copy-Item $Found.FullName $DenoExe -Force
}

# ---------------------------------------------------------------------------
# 5. mpv-2.dll (libmpv oficial do projeto mpv-winbuild; build x86_64 padrão,
#    sem a variante v3 que exige CPU mais nova)
# ---------------------------------------------------------------------------
$LibmpvDll = Join-Path $CacheDir "mpv-2.dll"
if (-not (Test-Path $LibmpvDll)) {
    Write-Host "consultando release do mpv-winbuild"
    $Assets = Get-GitHubReleaseAssets -Repo "shinchiro/mpv-winbuild-cmake"
    $Asset = $Assets | Where-Object { $_.name -match '^mpv-dev-x86_64-\d{8}-git-[0-9a-f]+\.7z$' } | Select-Object -First 1
    if (-not $Asset) { throw "asset mpv-dev-x86_64-*.7z não encontrado no release do mpv-winbuild" }
    $MpvArchive = Join-Path $CacheDir $Asset.name
    Get-File -Url $Asset.browser_download_url -Dest $MpvArchive -Label $Asset.name
    $Extract = Join-Path $CacheDir "mpv-extract"
    if (Test-Path $Extract) { Remove-Item -Recurse -Force $Extract }
    New-Item -ItemType Directory -Force -Path $Extract | Out-Null
    $SevenZip = Get-Command "7z.exe" -ErrorAction SilentlyContinue
    if ($SevenZip) {
        & $SevenZip.Source "x" $MpvArchive "-o$Extract" "-y" | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "falha ao extrair $($Asset.name) com 7z" }
    } else {
        & tar.exe -xf $MpvArchive -C $Extract
        if ($LASTEXITCODE -ne 0) { throw "falha ao extrair $($Asset.name) com tar" }
    }
    $Dll = Find-LibmpvDll -Dir $Extract
    if (-not $Dll) { throw "mpv-2.dll/libmpv-2.dll não encontrado dentro de $($Asset.name)" }
    Copy-Item $Dll.FullName $LibmpvDll -Force
}

# ---------------------------------------------------------------------------
# 6. Montagem do pacote
# ---------------------------------------------------------------------------
Write-Host "== montando $Stage"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force -Path $RuntimeBin | Out-Null

Copy-Item $Exe (Join-Path $Stage "youtube-local.exe") -Force
Copy-Item $YtDlp (Join-Path $RuntimeBin "yt-dlp.exe") -Force
Copy-Item $FFmpegExe (Join-Path $RuntimeBin "ffmpeg.exe") -Force
Copy-Item $DenoExe (Join-Path $RuntimeBin "deno.exe") -Force
Copy-Item $LibmpvDll (Join-Path $RuntimeBin "mpv-2.dll") -Force

Set-Content -Path (Join-Path $Stage "portable.txt") -Value "Modo portátil: os dados (configuração e biblioteca) ficam na pasta data\ ao lado deste executável." -Encoding ASCII

$Readme = @"
YouTube Local $Version (Windows x64, portátil)
=============================================

1. Extraia todo o conteúdo deste .zip para uma pasta gravável.
2. Execute youtube-local.exe. Não é necessário instalar Python, Node,
   ffmpeg, mpv nem navegador: tudo está em runtime\bin.

Dados
-----
Como portable.txt está presente, a configuração e a biblioteca ficam em
data\ ao lado do executável:
    data\config.json
    data\library\<id>\
Mova a pasta inteira para levar seus vídeos com você. Para usar os
caminhos padrão do Windows (%APPDATA%\YouTubeLocal) em vez do modo
portátil, apague portable.txt e a pasta data\.

Uso
---
- Busque vídeos no campo de busca (usa yt-dlp ytsearch, sem chave de API)
  ou cole uma URL do YouTube e pressione Enter / clique em Colar URL.
- Baixe com "Baixar" na busca; acompanhe o progresso no topo da janela.
- "Assistir" abre o player embutido (mpv). Atalhos: Espaço pausa,
  setas esquerda/direita avançam/voltam 5 s, M silencia, Esc volta.
- "Importar pasta legada" copia para a biblioteca os arquivos
  <id>.mp4 + <id>.info.json baixados pelo app legado (sem alterar a origem).
- "Excluir" remove o vídeo da biblioteca após confirmação.

Observações
-----------
- É preciso internet para buscar e baixar. Depois de baixado, o vídeo é
  reproduzido offline, sem anúncios.
- O download usa ffmpeg/deno embutidos; vídeos com DRM ou que exijam login
  não são suportados.
- Requer Windows 10/11 x64 com placa de vídeo com OpenGL.
"@
Set-Content -Path (Join-Path $Stage "LEIA-ME.txt") -Value $Readme -Encoding UTF8

# ---------------------------------------------------------------------------
# 7. Zip
# ---------------------------------------------------------------------------
Write-Host "== compactando $ZipPath"
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory(
    $Stage,
    $ZipPath,
    [System.IO.Compression.CompressionLevel]::Optimal,
    $false
)
$SizeMb = [math]::Round((Get-Item $ZipPath).Length / 1MB, 1)
Write-Host "== pronto: $ZipPath ($SizeMb MB)"
