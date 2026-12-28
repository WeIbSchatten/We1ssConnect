# Tries the Windows installer the ways the app's versions start it. Installs and removes the app,
# so it is for CI.
param([Parameter(Mandatory)] [string] $Setup, [Parameter(Mandatory)] [string] $Version)
$ErrorActionPreference = 'Stop'

function Wait-Until([scriptblock] $Condition, [string] $What) {
    foreach ($i in 1..60) {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 500
    }
    throw "timed out: $What"
}

# Up to 1.11.5: CreateProcess, which refuses (error 740) a program whose manifest demands an administrator.
$text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($Setup))
if ($text -notmatch 'requestedExecutionLevel level="asInvoker"') { throw 'the manifest demands rights of its own' }

# 1.14.0 to 1.14.4: started hidden. MainWindowHandle is that of a visible window only.
$start = [Diagnostics.ProcessStartInfo]::new($Setup)
$start.UseShellExecute = $true
$start.WindowStyle = 'Hidden'
$process = [Diagnostics.Process]::Start($start)
try {
    Wait-Until { $process.Refresh(); $process.MainWindowHandle -ne 0 } 'the window of an installer that was started hidden'
    "window: $($process.MainWindowTitle)"
} finally {
    if (-not $process.HasExited) { $process.Kill() }
}

$folder = "$env:ProgramFiles\WeIbSchatten\We1ssConnect"
$key = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\WeIbSchattenWe1ssConnect'
$install = Start-Process $Setup '/S' -Wait -PassThru
if ($install.ExitCode -ne 0) { throw "the installer ended with $($install.ExitCode)" }
foreach ($file in 'We1ssConnect.exe', 'we1ssconnect-core.exe', 'wintun.dll', 'uninstall.exe') {
    if (-not (Test-Path "$folder\$file")) { throw "$file was not installed" }
}
$installed = (Get-ItemProperty $key).DisplayVersion
if ($installed -ne $Version) { throw "installed $installed, not $Version" }

Start-Process "$folder\uninstall.exe" '/S' -Wait
Wait-Until { -not (Test-Path $folder) -and -not (Test-Path $key) } 'the uninstaller'
'installed, shown and removed'
