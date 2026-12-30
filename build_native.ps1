param([switch]$Release)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (Test-Path .cargo-local/bin/cargo.exe) {
        $env:RUSTUP_HOME = "$PSScriptRoot\.rustup"
        $env:CARGO_HOME = "$PSScriptRoot\.cargo-local"
        $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
        $env:Path = "$PSScriptRoot\.tools\mingw\bin;$env:CARGO_HOME\bin;$env:Path"
        $env:LIBRARY_PATH = "$env:RUSTUP_HOME\toolchains\$env:RUSTUP_TOOLCHAIN\lib\rustlib\x86_64-pc-windows-gnu\lib\self-contained"
    }
    $profile = if ($Release) { 'release' } else { 'debug' }
    if ($Release) {
        $env:CARGO_PROFILE_RELEASE_LTO = 'false'
        $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
        $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = '2'
        cargo build --locked -p lunavo --release
    } else {
        cargo build --locked -p lunavo
    }
    if ($LASTEXITCODE) { throw 'Cargo build failed' }
    if (!(Test-Path "target/$profile/libmpv-2.dll")) {
        foreach ($candidate in @($env:YAMUSIC_LIBMPV,'libmpv-2.dll','target/debug/libmpv-2.dll')) {
            if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) {
                Copy-Item -LiteralPath $candidate -Destination "target/$profile/libmpv-2.dll"
                break
            }
        }
    }
    if (!(Test-Path "target/$profile/libmpv-2.dll")) {
        Write-Warning 'Place libmpv-2.dll beside lunavo.exe or set YAMUSIC_LIBMPV.'
    }
} finally {
    Pop-Location
}
