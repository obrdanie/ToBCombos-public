# Builds the .exe to share, as dist\tobcombos.exe. It differs from `cargo build --release` in that:
# - the Visual C++ runtime is built in, so it also starts on PCs without it;
# - this PC's folder names, which include the user name, are left out.

$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }

# The last matching prefix wins, so the general one goes first.
$flags = @(
    '-Ctarget-feature=+crt-static'
    "--remap-path-prefix=$env:USERPROFILE=home"
    "--remap-path-prefix=$cargoHome=cargo"
    "--remap-path-prefix=$PSScriptRoot=tobcombos"
    '-Clink-arg=/PDBALTPATH:%_PDB%'
)
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $PSScriptRoot
try {
    # This variable, unlike RUSTFLAGS, allows spaces in paths.
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    cargo build --release --locked -p tob-app --target $target
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
    $targetFolder = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    Pop-Location
}
$built = Join-Path $targetFolder "$target\release\tobcombos.exe"

# Check the result, because a new dependency could bring either problem back.
$bytes = [IO.File]::ReadAllBytes($built)
$text = [Text.Encoding]::ASCII.GetString($bytes)
# Text in Windows' own format has two bytes per letter and can start at an odd position.
$wide = [Text.Encoding]::Unicode.GetString($bytes)
$wideOdd = [Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1)
foreach ($unwanted in 'vcruntime140', 'msvcp140', 'api-ms-win-crt', (Split-Path $env:USERPROFILE -Leaf)) {
    foreach ($form in $text, $wide, $wideOdd) {
        if ($form.IndexOf($unwanted, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            throw "The .exe contains '$unwanted', so it was not copied to dist."
        }
    }
}

$dist = Join-Path $PSScriptRoot 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item $built $dist
"Built $(Join-Path $dist 'tobcombos.exe') ($([math]::Round($bytes.Length / 1MB, 1)) MB)"
