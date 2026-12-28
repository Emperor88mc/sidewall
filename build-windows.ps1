# Builds Sidewall.exe and runs every test, side by side.
# Nothing is copied to the Desktop and nothing is uploaded. See "Building on Windows" in NOTES.md.
$ErrorActionPreference = 'Stop'
$tools = "$env:USERPROFILE\Tools"
$kit = "$tools\w64devkit-2.12.1"
$cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe"
foreach ($f in "$kit\w64devkit\bin\gcc.exe", $cargo) { if (-not (Test-Path $f)) { throw "Missing: $f" } }

# windres can't cope with the space in "Sidewall Source", so build through a link without one.
$src = "$tools\sidewall"
if (-not (Test-Path $src)) { New-Item -ItemType Junction -Path $src -Target $PSScriptRoot | Out-Null }
if ((Get-Item $src).Target -ne $PSScriptRoot) { throw "$src points somewhere else" }

# Rust asks for libgcc_eh, which this kit keeps inside libgcc. An empty one satisfies the linker.
$env:PATH = "$kit\w64devkit\bin;$env:PATH"
if (-not (Test-Path "$kit\rust-extra\libgcc_eh.a")) { New-Item -ItemType Directory -Force "$kit\rust-extra" | Out-Null; & ar.exe rcs "$kit\rust-extra\libgcc_eh.a" }
$env:LIBRARY_PATH = "$kit\rust-extra"
$env:SIDEWALL_RELEASE = '1' # stop rather than build without the icon and manifest

$run = {
    param($cargo, $src, $flags, $dir, $what)
    $ErrorActionPreference = 'Continue'
    Set-Location $src
    $env:RUSTFLAGS = $flags
    $env:CARGO_TARGET_DIR = "$src\$dir"
    & $cargo @what --locked --target x86_64-pc-windows-gnu 2>&1 | ForEach-Object { "$_" }
    "EXIT $LASTEXITCODE"
}
# Keeps this PC's folder names out of the exe.
$remap = "--remap-path-prefix=$env:USERPROFILE\.cargo=cargo --remap-path-prefix=$env:USERPROFILE\.rustup=rustup --remap-path-prefix=$src=sidewall"
# Without --no-gc-sections, unoptimised builds lose some links to Windows functions and crash on start.
$jobs = @(
    Start-Job $run -ArgumentList $cargo, $src, $remap, 'target', @('build', '--release', '--bin', 'Sidewall')
    Start-Job $run -ArgumentList $cargo, $src, '-C link-arg=-Wl,--no-gc-sections', 'target\t-nogc', @('test', '--no-fail-fast', '--lib', '--test', 'picks', '--test', 'store_screen', '--test', 'stopping')
    # The rest play out on a made-up PC, so nothing real is read or changed.
    Start-Job $run -ArgumentList $cargo, $src, '-C link-arg=-Wl,--no-gc-sections', 'target\t-pretend', @('test', '--no-fail-fast', '--features', 'pretend', '--test', 'ui', '--test', 'engine', '--test', 'launchers', '--test', 'old_undo', '--test', 'bare', '--test', 'monkey')
)
$bad = 0
foreach ($j in $jobs) {
    $out = @(Receive-Job $j -Wait -AutoRemoveJob)
    $out | Where-Object { $_ -notmatch '^\s+(Compiling|Blocking)' }
    if ($out[-1] -ne 'EXIT 0') { $bad = 1 }
}
if ($bad) { 'FAILED' } else { "OK: $PSScriptRoot\target\x86_64-pc-windows-gnu\release\Sidewall.exe" }
exit $bad
