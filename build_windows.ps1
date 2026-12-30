param([switch]$Setup, [string]$Compiler = 'makensis.exe', [string]$Python = 'python', [string]$SourcePatch = '')
# Windows x64. Keep the dependency archive pinned to the tested release.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (!$env:YAMUSIC_LIBMPV -and !(Test-Path libmpv-2.dll) -and !(Test-Path target/release/libmpv-2.dll) -and !(Test-Path target/debug/libmpv-2.dll)) {
        New-Item -ItemType Directory -Force target/release | Out-Null
        $archive = "target/mpv-dev.7z"
        $url = 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z'
        Invoke-WebRequest $url -OutFile $archive
        if ((Get-FileHash $archive).Hash -ne '9F7CB0C52E4E1297AA5AB2E33FE59273B81646A8D93B9361042D8D4C875D3AF5') {
            throw 'Unexpected mpv archive checksum'
        }
        $seven = "$env:ProgramFiles\7-Zip\7z.exe"
        if (!(Test-Path $seven)) { $seven = (Get-Command 7z.exe).Source }
        & $seven e $archive -otarget/release -aos -r libmpv-2.dll
        if ($LASTEXITCODE) { throw 'libmpv extraction failed' }
    }
    & .\build_native.ps1 -Release
    $packArgs = @('packaging/windows/package_release.py', '--exe', 'target/release/lunavo.exe',
        '--dll', 'target/release/libmpv-2.dll', '--output', 'target')
    if ($SourcePatch) { $packArgs += @('--source-patch', $SourcePatch) }
    if ($Setup) { $packArgs += @('--setup', '--makensis', $Compiler) }
    & $Python @packArgs
    if ($LASTEXITCODE) { throw 'Windows release packaging failed' }
} finally {
    Pop-Location
}
