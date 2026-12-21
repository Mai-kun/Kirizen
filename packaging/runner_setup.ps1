# Lead-only per-user lifecycle on a disposable GitHub-hosted Windows runner
# or explicitly authorized Windows 11 host. Use pwsh 7 x64.
# Supply RUNNER_ENVIRONMENT from the runner.environment context. The caller
# must independently pin the baseline installer and candidate manifest.
# This tests Inno directly. It does not qualify client-side update dispatch,
# interactive consent, a standard-user token, or any OS other than the runner.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Baseline,
    [Parameter(Mandatory)][string]$Candidate,
    [Parameter(Mandatory)][string]$Manifest,
    [switch]$AuthorizedHost,
    [string]$HostConsent
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-Lifecycle([bool]$Condition, [string]$Check) {
    if (!$Condition) { throw "Inno lifecycle failed at $Check. Check the reported fixture directory before cleanup." }
}

Assert-Lifecycle ($IsWindows -and [Environment]::Is64BitProcess) 'Windows x64'
if ($AuthorizedHost) {
    Assert-Lifecycle ($HostConsent -ceq 'Temporary Kirizen setup lifecycle' -and
        !$env:GITHUB_ACTIONS -and [Environment]::UserInteractive) 'explicit host authorization'
} else {
    Assert-Lifecycle ($env:GITHUB_ACTIONS -ceq 'true' -and
        $env:RUNNER_ENVIRONMENT -ceq 'github-hosted' -and $env:RUNNER_OS -ceq 'Windows' -and
        $env:RUNNER_TEMP) 'hosted Windows x64 only'
}

function Get-Digest([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    Assert-Lifecycle ($item -is [IO.FileInfo] -and
        !($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'ordinary file'
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

$Baseline = (Get-Item -LiteralPath $Baseline).FullName
$Candidate = (Get-Item -LiteralPath $Candidate).FullName
$reference = Get-Content -LiteralPath $Manifest -Raw -Encoding UTF8 | ConvertFrom-Json
$digest = $reference.artifacts.'kirizen-0.1.1-windows-x64-setup.exe'
Assert-Lifecycle ($reference.version -ceq '0.1.1' -and $reference.platform -ceq 'Windows x64' -and
    (Get-Digest $Candidate) -eq $digest -and (Get-Digest $Baseline) -ne $digest) 'distinct inputs and candidate identity'
$payload = @($reference.payload.PSObject.Properties.Name)
foreach ($required in 'kirizen.exe','kirizen-listener.exe','kirizen-settings.exe','kirizen-recorder.exe',
    'LICENSE','USAGE.md','THIRD_PARTY_NOTICES.txt') {
    Assert-Lifecycle ($required -cin $payload) 'complete candidate inventory'
}
foreach ($name in $payload) {
    Assert-Lifecycle ($name -cmatch '^[a-zA-Z0-9_-][a-zA-Z0-9_.-]*$' -and
        $reference.payload.$name -cmatch '^[a-f0-9]{64}$') 'flat payload and valid hash'
}

$subkey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{CD913B3C-90FD-410E-B9A0-E2AB6366FC7B}_is1'
$registration = "HKCU:\$subkey"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Kirizen'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'Kirizen Capture.lnk'
$local = [Environment]::GetFolderPath('LocalApplicationData')
$data = "$local\Kirizen"
$install = "$local\Programs\Kirizen"
$sessionName = 'Kirizen-QA-' + [guid]::NewGuid().ToString('N')
$work = if ($AuthorizedHost) {
    Join-Path $PSScriptRoot "..\target\$sessionName"
} else {
    Join-Path $env:RUNNER_TEMP $sessionName
}
$work = [IO.Path]::GetFullPath($work)
$fixtures = @{}
$shell = New-Object -ComObject WScript.Shell

function Assert-Absent([string]$Path) {
    Assert-Lifecycle (!(Test-Path -LiteralPath $Path)) "unexpected existing item $([IO.Path]::GetFileName($Path))"
}

function Assert-LocalFolder([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    Assert-Lifecycle ($item -is [IO.DirectoryInfo] -and
        $item.FullName -match '^[A-Za-z]:\\' -and
        [IO.DriveInfo]::new($item.Root.FullName).DriveType -eq 'Fixed') 'local fixed directory'
    while ($null -ne $item) {
        Assert-Lifecycle (!($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'ordinary directory tree'
        $item = $item.Parent
    }
}

function Assert-Scope {
    Assert-Absent "HKLM:\$subkey"
    Assert-Absent "HKLM:\Software\WOW6432Node\$($subkey.Substring(9))"
    Assert-Absent (Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'Kirizen')
    Assert-Absent (Join-Path ([Environment]::GetFolderPath('CommonDesktopDirectory')) 'Kirizen Capture.lnk')
    if (Test-Path -LiteralPath $run) {
        Assert-Lifecycle ('Kirizen' -notin (Get-Item -LiteralPath $run).GetValueNames()) 'startup remains off'
    }
    Assert-Lifecycle (@(Get-Process | Where-Object ProcessName -In @(
        'kirizen', 'kirizen-settings', 'kirizen-recorder', 'kirizen-listener')).Count -eq 0) 'no running apps'
    foreach ($path in $fixtures.Keys) {
        Assert-Lifecycle ((Get-Digest $path) -eq $fixtures[$path]) 'synthetic data unchanged'
    }
}

function Assert-Removed {
    Assert-Scope
    foreach ($path in $registration,$menu,$desktop,$install) { Assert-Absent $path }
}

function Assert-Installed([string]$Version, [bool]$WithDesktop) {
    Assert-Scope
    $key = Get-Item -LiteralPath $registration
    Assert-Lifecycle ($key.GetValue('DisplayVersion') -ceq $Version -and
        $key.GetValue('Inno Setup: App Path') -eq $install -and
        $key.GetValue('UninstallString').Trim('"') -eq "$install\unins000.exe") 'registered version and directory'
    foreach ($file in 'unins000.exe','unins000.dat') { [void](Get-Digest "$install\$file") }
    Assert-Absent "$install\kirizen.portable"
    if ($Version -ceq '0.1.1') {
        foreach ($file in $payload) {
            Assert-Lifecycle ((Get-Digest "$install\$file") -eq $reference.payload.$file) "$file installed hash"
        }
    }
    $links = @("$menu\Kirizen Capture.lnk","$menu\Kirizen Settings.lnk","$menu\Kirizen Recorder.lnk")
    $targets = @('kirizen.exe','kirizen-settings.exe','kirizen-recorder.exe','kirizen.exe')
    if ($WithDesktop) { $links += $desktop } else { Assert-Absent $desktop }
    Assert-Lifecycle (@(Get-ChildItem -LiteralPath $menu -Filter '*.lnk').Count -eq 3) 'unique Start Menu links'
    for ($i = 0; $i -lt $links.Count; $i++) {
        Assert-Lifecycle ((Get-Digest $links[$i]) -eq $key.GetValue("KirizenLink$i")) 'shortcut ownership'
        $link = $shell.CreateShortcut($links[$i])
        Assert-Lifecycle ($link.TargetPath -eq "$install\$($targets[$i])" -and !$link.Arguments) 'shortcut target'
    }
}

function Invoke-Transaction([string]$Step, [string]$Exe, [string]$Options = '', [string]$Reject = '') {
    $log = "$work\$Step.log"
    $options += " /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=`"$log`""
    if ($Exe -eq $Candidate -or $Exe -eq $Baseline) {
        $options += ' /SP- /CURRENTUSER /LANG=en'
        if ($AuthorizedHost) { $options += " /DIR=`"$install`" /TASKS=`"`"" }
    }
    $child = Start-Process -FilePath $Exe -ArgumentList $options -WorkingDirectory $work -PassThru -WindowStyle Hidden
    [void]$child.Handle
    Assert-Lifecycle ($child.WaitForExit(120000)) "$Step timeout"
    Write-Host "$Step exit $($child.ExitCode)"
    if ($Reject) {
        Assert-Lifecycle ($child.ExitCode -eq 7 -and
            (Select-String -LiteralPath $log -SimpleMatch -Pattern $Reject -Quiet)) "$Step refusal"
    } else {
        Assert-Lifecycle ($child.ExitCode -eq 0) "$Step transaction"
    }
}

function Invoke-Removal([string]$Step, [switch]$Sentinel) {
    Invoke-Transaction $Step "$install\unins000.exe"
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (((Test-Path -LiteralPath "$install\unins000.exe") -or
            (!$Sentinel -and (Test-Path -LiteralPath $install))) -and $clock.ElapsedMilliseconds -lt 15000) {
        Start-Sleep -Milliseconds 100
    }
    if ($Sentinel) {
        Assert-Scope
        foreach ($path in $menu,$desktop,$registration) { Assert-Absent $path }
        Assert-Lifecycle ($AuthorizedHost -and $install -ceq "$local\Programs\$sessionName") 'private fixture location'
        Assert-LocalFolder $install
        $marker = Join-Path $install 'synthetic-user-file.txt'
        Assert-Lifecycle (@(Get-ChildItem -LiteralPath $install -Force).Count -eq 1 -and
            (Get-Digest $marker) -eq $fixtures[$marker]) 'uninstall preserved only synthetic user file'
        # Delete exactly the verified fixture. Never recursively remove a tree.
        Remove-Item -LiteralPath $marker
        $fixtures.Remove($marker)
        [IO.Directory]::Delete($install, $false)
    }
    Assert-Removed
}

Assert-Removed
Assert-Absent 'HKCU:\Software\Kirizen'
Assert-Absent $work
$os = Get-CimInstance Win32_OperatingSystem
$administrator = [Security.Principal.WindowsPrincipal]::new(
    [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Write-Host "OS build $($os.BuildNumber) product type $($os.ProductType) administrator token $administrator"
Write-Host "Candidate SHA256 $digest"
if ($AuthorizedHost) {
    Assert-Lifecycle ((Get-Digest $Baseline) -eq 'd84a7da6d277f4d3728bbc958e446cff0be191f857857aaa3f95f094b7e3e003') '0.1.0 Inno reference'
    Assert-Lifecycle (!$administrator -and $os.ProductType -eq 1 -and [int]$os.BuildNumber -ge 22000 -and
        $local -eq $env:LOCALAPPDATA) 'unelevated Windows 11 host'
    Assert-Absent "HKCU:\Software\WOW6432Node\$($subkey.Substring(9))"
    Assert-Absent "$env:ProgramFiles\Kirizen"
    Assert-Absent "${env:ProgramFiles(x86)}\Kirizen"
    Assert-LocalFolder "$local\Programs"
    Assert-LocalFolder (Split-Path -Parent $desktop)
    Assert-LocalFolder (Split-Path -Parent $menu)
    Assert-LocalFolder (Split-Path -Parent $work)
    $install = "$local\Programs\$sessionName"
    Assert-Removed
    # Do not read, launch an app against or write any existing Kirizen profile.
    # Only the Inno package runs. Ordinary OS installer caches may persist.
    [void](New-Item -ItemType Directory -Path $work)
    Write-Host "Temporary host test $sessionName"
    Invoke-Transaction 'fresh' $Candidate
    Assert-Installed '0.1.1' $false
    Invoke-Removal 'remove-fresh'
    Invoke-Transaction 'baseline' $Baseline
    Assert-Installed '0.1.0' $false
    Assert-Lifecycle ((Get-Digest "$install\kirizen-settings.exe") -ne $reference.payload.'kirizen-settings.exe') 'distinct baseline'
    $sentinel = Join-Path $install 'synthetic-user-file.txt'
    Assert-Absent $sentinel
    [IO.File]::WriteAllText($sentinel, $sessionName)
    $fixtures[$sentinel] = Get-Digest $sentinel
    Invoke-Transaction 'silent-upgrade' $Candidate
    Assert-Installed '0.1.1' $false
    Invoke-Transaction 'downgrade' $Baseline -Reject 'Cannot replace a newer'
    Assert-Installed '0.1.1' $false
    Move-Item -LiteralPath "$install\kirizen-recorder.exe" -Destination "$work\missing-recorder.exe"
    Move-Item -LiteralPath "$menu\Kirizen Recorder.lnk" -Destination "$work\missing-recorder.lnk"
    Invoke-Transaction 'repair' $Candidate
    Assert-Installed '0.1.1' $false
    Invoke-Removal 'remove-upgrade' -Sentinel
    Write-Host 'PASS per-user fresh install, upgrade, downgrade refusal, repair, shortcut checks, removal and preserved sentinel'
    return
}
Assert-Absent $data
[void](New-Item -ItemType Directory -Path $work)
$blocked = Join-Path $work 'Occupied Folder'
[void](New-Item -ItemType Directory -Path $blocked)
[IO.File]::WriteAllText("$blocked\kirizen.portable", 'keep')
$fixtures["$blocked\kirizen.portable"] = Get-Digest "$blocked\kirizen.portable"
Invoke-Transaction 'occupied' $Candidate "/DIR=`"$blocked`"" 'Choose an empty local folder'
Assert-Removed
Assert-Lifecycle (@(Get-ChildItem -LiteralPath $blocked -Force).Count -eq 1) 'occupied folder untouched'

Invoke-Transaction 'fresh' $Candidate
Assert-Installed '0.1.1' $false
Assert-Absent $data
[void](New-Item -ItemType Directory -Path "$data\Kirizen-History-v1")
[IO.File]::WriteAllText("$data\settings.ini", "version=0`nlanguage=english`ntheme=dark`naccent=14796c`n")
[IO.File]::WriteAllText("$data\recorder.ini", "version=1`nformat=0`nmp4=0,2,1,0`ngif=1,1,0,1`nsystem=`npreferred_mic=`ngain=3,3`ncursor=0`ncountdown=1`npause=3`nstop=4`n")
foreach ($name in 'Kirizen-History-v1\fixture.png','export.png','recording.mp4') {
    [IO.File]::WriteAllText("$data\$name", 'synthetic retention sentinel')
}
foreach ($item in Get-ChildItem -LiteralPath $data -File -Recurse) {
    $fixtures[$item.FullName] = Get-Digest $item.FullName
}
Assert-Lifecycle ($fixtures.Count -eq 6) 'complete retention fixture set'

# The only launched GUI is Settings on the isolated runner. Never open capture
# or audio and never kill a process if the refusal or close checks fail.
$app = Start-Process -FilePath "$install\kirizen-settings.exe" -PassThru
try {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 100
        $app.Refresh()
    } until ($app.HasExited -or $app.MainWindowHandle -ne 0 -or $clock.ElapsedMilliseconds -gt 20000)
    Assert-Lifecycle (!$app.HasExited -and $app.MainWindowTitle -like 'Kirizen*Settings' -and
        $app.Responding) 'installed Settings launch'
    Invoke-Transaction 'busy' $Candidate -Reject 'Finish recording'
    $app.Refresh()
    Assert-Lifecycle (!$app.HasExited -and $app.Responding) 'active Settings preserved'
} finally {
    if (!$app.HasExited) { Assert-Lifecycle ($app.CloseMainWindow() -and $app.WaitForExit(15000)) 'Settings close' }
}
Assert-Installed '0.1.1' $false

# Simulate damage by moving only two files just verified above.
Move-Item -LiteralPath "$install\kirizen-recorder.exe" -Destination "$work\missing-recorder.exe"
Move-Item -LiteralPath "$menu\Kirizen Recorder.lnk" -Destination "$work\missing-recorder.lnk"
Invoke-Transaction 'repair' $Candidate '/TASKS="desktopicon"'
Assert-Installed '0.1.1' $true
Invoke-Transaction 'deselect' $Candidate '/TASKS=""'
Assert-Installed '0.1.1' $false
Invoke-Removal 'remove'

$install = "$work\Custom path $([char]0x42F)"
Assert-Removed
Invoke-Transaction 'baseline' $Baseline "/DIR=`"$install`" /TASKS=`"desktopicon`""
Assert-Installed '0.1.0' $true
Assert-Lifecycle ((Get-Digest "$install\kirizen-settings.exe") -ne $reference.payload.'kirizen-settings.exe') 'distinct upgrade payload'
Invoke-Transaction 'silent-upgrade' $Candidate
Assert-Installed '0.1.1' $true
Invoke-Transaction 'downgrade' $Baseline -Reject 'Cannot replace a newer'
Assert-Installed '0.1.1' $true
Invoke-Removal 'remove-custom'
Write-Host 'PASS per-user install, Settings, refusal, repair, Unicode path, upgrade, removal and data preservation'
