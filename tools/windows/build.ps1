# Build both Windows frontends with the exact generator pinned by the workspace.
# Keep the installed CLI and Cargo's checkout untouched.
[CmdletBinding()]
param([ValidateSet('build', 'package', 'check', 'prepare')][string]$Action = 'build')

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$manifest = Get-Content -Raw "$root\Cargo.toml"
if ($manifest -notmatch '(?m)^bern\s*=\s*\{\s*git\s*=\s*"([^"]+)",\s*rev\s*=\s*"([0-9a-f]{40})"') {
    throw "Cannot identify the pinned Bern dependency in Cargo.toml"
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

# Both architectures ship the same runtime selection policy. Check the linked
# GUI executable in the release tree and the installer staging directory.
function Assert-WindowsFrontends([string]$Program) {
    $bytes = [IO.File]::ReadAllBytes($Program)
    $image = [Text.Encoding]::ASCII.GetString($bytes)
    if (!$image.Contains('interface: WinUI 3 on ') -or
        !$image.Contains('interface: the system XAML in XAML Islands')) {
        throw "Missing WinUI 3 or XAML Islands entry point in $Program"
    }
    $dir = Split-Path -Parent $Program
    foreach ($dll in Get-DirectImports $bytes) {
        if ($dll -in 'Microsoft.UI.Xaml.dll', 'Wintab32.dll') {
            throw "Optional dependency $dll must be loaded dynamically in $Program"
        }
        if ($dll -match '^(?:(?:msvcp|vcruntime|concrt)14\d\w*|Microsoft\.WindowsAppRuntime\.Bootstrap)\.dll$' -and
            !(Test-Path -LiteralPath (Join-Path $dir $dll) -PathType Leaf)) {
            throw "Missing app-local dependency $dll beside $Program"
        }
    }
    Write-Host "Verified WinUI 3, XAML Islands and app-local imports in $Program"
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
    $env:BERN_WINDOWS_STARTUP = 'parallel'
    $bern = Join-Path $cli 'debug\bern.exe'
    if ($Action -eq 'build') {
        Invoke-Checked $bern build --target windows --release
    } else {
        Invoke-Checked $bern $Action --target windows
    }
    if ($Action -in 'build', 'package') {
        Assert-WindowsFrontends (Join-Path $root 'target\bern\windows\Misarin2\misarin2.exe')
    }
    if ($Action -eq 'package') {
        Assert-WindowsFrontends (Join-Path $root 'target\bern\windows\package\Misarin2\misarin2.exe')
    }
} finally {
    $env:BERN_WINDOWS_STARTUP = $previous
    Pop-Location
}
