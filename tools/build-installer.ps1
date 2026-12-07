# Builds dist\v<version>\Ongaku-<version>.exe and Ongaku-Setup-<version>.exe.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Push-Location $root
try {
    # Keeps the name of whoever built it out of the exes, and builds in Microsoft's C runtime,
    # which a fresh Windows does not have.
    $env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~ -Ctarget-feature=+crt-static"
    # The same for libopus, whose C code names its own source files.
    $env:CL = "/d1trimfile:$env:USERPROFILE\"
    cargo build --release --locked -p ongaku-app
    if ($LASTEXITCODE) { throw 'The app did not build.' }
    $env:ONGAKU_PAYLOAD = "$root\target\release\ongaku.exe"
    cargo build --release --locked -p ongaku-setup
    if ($LASTEXITCODE) { throw 'The setup did not build.' }
    foreach ($exe in 'ongaku', 'ongaku-setup') {
        $text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes("$root\target\release\$exe.exe"))
        if ($text -match '(?i)vcruntime140|api-ms-win-crt') { throw "$exe needs the Visual C++ runtime." }
        if ($text.Contains($env:USERPROFILE)) { throw "$exe contains $env:USERPROFILE." }
    }
    $version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
    $dist = "$root\dist\v$version"
    New-Item -ItemType Directory -Force $dist | Out-Null
    $files = "$dist\Ongaku-$version.exe", "$dist\Ongaku-Setup-$version.exe"
    Copy-Item target\release\ongaku.exe $files[0]
    Copy-Item target\release\ongaku-setup.exe $files[1]
    # Signed, so installed copies and Seikatsu accept them. The suite's key lives outside the project.
    $key = "$env:USERPROFILE\.seikatsu-release\update.key"
    $signer = "$root\..\Seikatsu\node_modules\@tauri-apps\cli\tauri.js"
    if ((Test-Path $key) -and (Test-Path $signer)) {
        foreach ($file in $files) {
            node $signer signer sign -f $key -p '' $file | Out-Null
            if ($LASTEXITCODE) { throw 'Signing failed.' }
        }
        cargo test --release --locked -p ongaku-app own_build -- --ignored
        if ($LASTEXITCODE) { throw 'Ongaku would refuse this exe as an update.' }
    } else {
        Write-Warning 'No signing key here. Installed copies of Ongaku will refuse this exe as an update.'
    }
    Get-Item "$dist\*"
} finally {
    $env:RUSTFLAGS = $null
    $env:CL = $null
    $env:ONGAKU_PAYLOAD = $null
    Pop-Location
}
