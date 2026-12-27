# Builds the .exe to share, as dist\tobcombos.exe. It differs from `cargo build --release` in that:
# - the Visual C++ runtime is built in, so it also starts on PCs without it;
# - this PC's folder names, which include the user name, are left out.
# It also writes dist\THIRD-PARTY-NOTICES.txt, with the licenses of the libraries and fonts in the .exe.
# Share both files together: many of those licenses require it.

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

# The text of the notices file. It stops the build if a library's license text cannot be found.
function Get-ThirdPartyNotices {
    $metadata = cargo metadata --format-version 1 --locked --filter-platform $target | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }
    # Only this lists just what goes into the .exe, without build and test tools.
    $tree = cargo tree --locked -p tob-app -e normal --target $target --prefix none -f '{p}'
    if ($LASTEXITCODE -ne 0) { throw 'cargo tree failed.' }
    $used = @{}
    foreach ($line in $tree) {
        $name, $version = ($line -split ' ')[0, 1]
        $used["$name $($version.TrimStart('v'))"] = $true
    }
    # Packages without a source are this project's own.
    $packages = @($metadata.packages | Where-Object { $_.source -and $used["$($_.name) $($_.version)"] })

    $apache = Join-Path $PSScriptRoot 'LICENSE-APACHE'
    $texts = [ordered]@{}
    $list = foreach ($package in $packages | Sort-Object name, version) {
        $id = "$($package.name) $($package.version)"
        $folder = Split-Path $package.manifest_path
        $files = @(Get-ChildItem $folder -Recurse -File | Where-Object {
            $_.Extension -ne '.rs' -and
            ($_.FullName.Substring($folder.Length) -match 'licen[sc]e|copying|copyright|notice' -or
                # The fonts' licenses have names of their own.
                ($package.name -eq 'epaint_default_fonts' -and $_.Extension -eq '.txt')) -and
            # Where there is a choice, the GPL is not the one used.
            -not ($_.Name -match 'GPL' -and $package.license -match ' OR ')
        } | ForEach-Object FullName)
        # Some packages leave their license text out.
        if (-not $files) {
            if ($package.license -match 'Apache-2\.0') { $files = @($apache) }
            elseif ($package.license -eq 'BSL-1.0') { $files = @(Join-Path $PSScriptRoot 'notices\BSL-1.0.txt') }
            else { throw "$id ($($package.license)) has no license text. Add it to the notices folder and to this script." }
            # AccessKit has code from Chromium, and names that license file without including it.
            if (Get-ChildItem $folder -Recurse -Filter *.rs | Select-String 'LICENSE\.chromium' -List) {
                $files += Join-Path $PSScriptRoot 'notices\chromium.txt'
            }
        }
        foreach ($file in $files) {
            $content = [IO.File]::ReadAllText($file).Trim()
            # Texts that differ only in spacing are listed once.
            $key = $content -replace '\s+', ' '
            if (-not $texts.Contains($key)) {
                $texts[$key] = @{ Content = $content; Users = New-Object Collections.Generic.List[string] }
            }
            if (-not $texts[$key].Users.Contains($id)) { $texts[$key].Users.Add($id) }
        }
        $authors = if ($package.authors) { ", by $($package.authors -join ', ')" }
        "- $id ($($package.license))$authors"
        if ($package.repository) { "  $($package.repository)" }
    }

    # Rust's own library is in the .exe too, and Rust comes with the notices for it.
    $rust = Join-Path (rustc --print sysroot) 'share\doc\rust\COPYRIGHT-library.html'
    if (-not (Test-Path $rust)) { throw "$rust is missing. Run: rustup component add rust-docs" }
    $rustText = [IO.File]::ReadAllText($rust) -replace '(?s)<head>.*?</head>' -replace '<[^>]+>'
    $rustText = [Net.WebUtility]::HtmlDecode($rustText) -replace '[ \t]+(?=\r?\n)' -replace '(\r?\n){3,}', "`n`n"

    $line = '=' * 80
    'THIRD-PARTY NOTICES FOR TOBCOMBOS'
    ''
    'ToBCombos itself is licensed under MIT OR Apache-2.0. Its word lists and letter shapes come from'
    'Towers of Babble and belong to the developer of the game.'
    ''
    'tobcombos.exe also contains the libraries and fonts below. Their license texts follow the list, and'
    'the notices for the Rust standard library come last. Where a library offers a choice of licenses'
    'that includes the GPL, it is used under the other one.'
    ''
    $list
    foreach ($text in $texts.Values) {
        ''
        $line
        "Used by: $($text.Users -join ', ')"
        $line
        ''
        $text.Content
    }
    ''
    $line
    'The Rust standard library'
    $line
    ''
    $rustText.Trim()
}

$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $PSScriptRoot
try {
    # This variable, unlike RUSTFLAGS, allows spaces in paths.
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    cargo build --release --locked -p tob-app --target $target
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
    $notices = (Get-ThirdPartyNotices) -join "`n"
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
$noticesFile = Join-Path $dist 'THIRD-PARTY-NOTICES.txt'
[IO.File]::WriteAllText($noticesFile, ($notices -replace '\r?\n', "`r`n") + "`r`n")
"Built $(Join-Path $dist 'tobcombos.exe') ($([math]::Round($bytes.Length / 1MB, 1)) MB)"
"Wrote $noticesFile"
