# Build a Windows target (`windows-win11` for WinUI 3 or `windows-win10` for
# XAML Islands) with the exact generator pinned by the workspace.
# Keep the installed CLI and Cargo's checkout untouched.
[CmdletBinding()]
param(
    [ValidateSet('build', 'package', 'check', 'prepare')][string]$Action = 'build',
    [ValidateSet('windows-win11', 'windows-win10', 'windows')][string]$Target = 'windows-win11'
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$lockfile = Get-Content -Raw "$root\Cargo.lock"
if ($lockfile -notmatch '(?ms)\[\[package\]\]\s+name\s*=\s*"bern"\s+version\s*=\s*"[^"]+"\s+source\s*=\s*"git\+([^"?#]+)(?:\?[^"#]*)?#([0-9a-f]{40})"') {
    throw "Cannot identify the locked Bern dependency in Cargo.lock"
}
$repository = $Matches[1]
$revision = $Matches[2]
$cache = Join-Path $root 'target\bern-windows'
# Revisions can change the IR without a crate version bump.
$source = Join-Path $cache $revision
$cli = Join-Path $source 'target'

function Invoke-Checked([string]$Program) {
    & $Program @args
    if ($LASTEXITCODE -ne 0) { throw "$Program failed with exit code $LASTEXITCODE" }
}

# Direct imports are resolved before Windows can run the fallback code.
# Read the PE32+ import directory in both x64 and ARM64 builds. This doesn't
# require a developer shell or a matching DLL already installed on the runner.
function Get-DirectImports([byte[]]$Bytes) {
    $pe = [BitConverter]::ToInt32($Bytes, 0x3c)
    $optional = $pe + 24
    if ([BitConverter]::ToUInt32($Bytes, $pe) -ne 0x4550 -or
        [BitConverter]::ToUInt16($Bytes, $optional) -ne 0x20b) {
        throw "Expected a PE32+ Windows executable"
    }
    $count = [BitConverter]::ToUInt16($Bytes, $pe + 6)
    $sections = $optional + [BitConverter]::ToUInt16($Bytes, $pe + 20)
    function Resolve-ImageOffset([int]$Rva) {
        for ($i = 0; $i -lt $count; $i++) {
            $section = $sections + 40 * $i
            $relative = $Rva - [BitConverter]::ToInt32($Bytes, $section + 12)
            if ($relative -ge 0 -and $relative -lt [BitConverter]::ToInt32($Bytes, $section + 16)) {
                return [BitConverter]::ToInt32($Bytes, $section + 20) + $relative
            }
        }
        throw "Invalid PE section address $Rva"
    }
    $imports = Resolve-ImageOffset ([BitConverter]::ToInt32($Bytes, $optional + 120))
    $size = [BitConverter]::ToInt32($Bytes, $optional + 124)
    for ($entry = $imports; $entry + 20 -le $imports + $size; $entry += 20) {
        $rva = [BitConverter]::ToInt32($Bytes, $entry + 12)
        if (!$rva) { return }
        $start = Resolve-ImageOffset $rva
        $end = [Array]::IndexOf($Bytes, [byte]0, $start)
        [Text.Encoding]::ASCII.GetString($Bytes, $start, $end - $start)
    }
    throw "Unterminated PE import table"
}

# Verify that the linked GUI executable matches the target's frontend policy
# and ships all required app-local runtime DLLs beside it.
function Assert-WindowsFrontends([string]$Program, [string]$TargetName) {
    $bytes = [IO.File]::ReadAllBytes($Program)
    $image = [Text.Encoding]::ASCII.GetString($bytes)
    $expectWinUi = $TargetName -in 'windows-win11', 'windows'
    $expectIslands = $TargetName -in 'windows-win10', 'windows'
    $hasWinUi = $image.Contains('interface: WinUI 3 on ')
    $hasIslands = $image.Contains('interface: the system XAML in XAML Islands')
    if ($expectWinUi -and !$hasWinUi) {
        throw "Missing WinUI 3 entry point in $Program for $TargetName"
    }
    if (!$expectWinUi -and $hasWinUi) {
        throw "Unexpected WinUI 3 entry point in $Program for $TargetName"
    }
    if ($expectIslands -and !$hasIslands) {
        throw "Missing XAML Islands entry point in $Program for $TargetName"
    }
    if (!$expectIslands -and $hasIslands) {
        throw "Unexpected XAML Islands entry point in $Program for $TargetName"
    }
    $dir = Split-Path -Parent $Program
    foreach ($dll in Get-DirectImports $bytes) {
        if ($dll -in 'Microsoft.UI.Xaml.dll', 'Wintab32.dll') {
            throw "Optional dependency $dll must be loaded dynamically in $Program"
        }
        if (!$expectWinUi -and $dll -eq 'Microsoft.WindowsAppRuntime.Bootstrap.dll') {
            throw "Unexpected Windows App Runtime dependency $dll in $Program for $TargetName"
        }
        if ($dll -match '^(?:(?:msvcp|vcruntime|concrt)14\d\w*|Microsoft\.WindowsAppRuntime\.Bootstrap)\.dll$' -and
            !(Test-Path -LiteralPath (Join-Path $dir $dll) -PathType Leaf)) {
            throw "Missing app-local dependency $dll beside $Program"
        }
    }
    Write-Host "Verified $TargetName frontend(s) and app-local imports in $Program"
}

# Prefer a local copy of the exact commit. Git reads its object database only.
function Find-BernSource {
    $cargoHome = $env:CARGO_HOME
    if (!$cargoHome) { $cargoHome = Join-Path $HOME '.cargo' }
    $key = $revision.Substring(0, 7)
    foreach ($item in Get-ChildItem "$cargoHome\git\checkouts\bern-*\$key" -Directory -ErrorAction SilentlyContinue) {
        if ((git -C $item.FullName rev-parse HEAD) -eq $revision) { return $item.FullName }
    }
    return $repository
}

$previous = $env:BERN_WINDOWS_STARTUP
Push-Location $root
try {
    if (!(Test-Path -LiteralPath "$source\.git\index" -PathType Leaf)) {
        $upstream = Find-BernSource
        Invoke-Checked git init --quiet $source
        Invoke-Checked git -C $source config core.autocrlf false
        Invoke-Checked git -C $source fetch --quiet --depth=1 --no-tags $upstream $revision
        Invoke-Checked git -C $source checkout --quiet --detach $revision
    }
    $head = Invoke-Checked git -C $source rev-parse --verify HEAD
    $changes = Invoke-Checked git -C $source status --porcelain --untracked-files=normal
    if ($head -ne $revision -or $changes) {
        throw "Expected a clean Bern checkout at $revision in $source"
    }
    Invoke-Checked cargo build --locked --manifest-path (Join-Path $source 'Cargo.toml') --target-dir $cli --package bern-cli
    if ($Action -eq 'prepare') { return }

    # The engine can construct on an MTA without synchronous UI services.
    # Only the first ordinary WinUI 3 launch opts in. Islands stays synchronous.
    if ($Target -in 'windows-win11', 'windows') {
        $env:BERN_WINDOWS_STARTUP = 'parallel'
    } else {
        Remove-Item Env:BERN_WINDOWS_STARTUP -ErrorAction SilentlyContinue
    }
    $bern = Join-Path $cli 'debug\bern.exe'
    if ($Action -eq 'build') {
        Invoke-Checked $bern build --target $Target --release
    } else {
        Invoke-Checked $bern $Action --target $Target
    }
    if ($Action -in 'build', 'package') {
        Assert-WindowsFrontends (Join-Path $root "target\bern\$Target\Misarin2\misarin2.exe") $Target
    }
    if ($Action -eq 'package') {
        Assert-WindowsFrontends (Join-Path $root "target\bern\$Target\package\Misarin2\misarin2.exe") $Target
    }
} finally {
    $env:BERN_WINDOWS_STARTUP = $previous
    Pop-Location
}
