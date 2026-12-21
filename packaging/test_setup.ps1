# Windows PowerShell 5.1 x64. Lead only. Never run on a development machine.
# Use an isolated, disposable Windows 11 x64 snapshot called KZ-INNO-QA.
# Sign in as a fresh local standard user "KZ QA " plus U+042F. Use default
# C: folders, a local interactive Explorer session and required runtimes.
# Disable networking, shared folders/drives, clipboard sharing and sync.
# No personal data, other users or competing writers. VM checks cannot prove
# snapshot status, isolation, provenance or absence of concurrent writers.
#
# Copy each reviewed manifest.json and kirizen-VERSION-windows-x64-setup.exe
# into %USERPROFILE%\Packages\VERSION. Obtain manifest pins independently
# from trusted build evidence before transfer. Pins do not authenticate a
# publisher. Optional 0.0.9 is an Inno test fixture with changed payload.
# powershell.exe -NoProfile -NonInteractive -File .\test_setup.ps1 @ARGS@
# Replace @ARGS@ with -DisposableVm -CandidateManifestSha256 <0.1.0 pin>
# and optionally -BaselineManifestSha256 <0.0.9 pin> and -ExerciseStartup.
# The latter authorizes a temporary real Run entry in this guest only.
#
# Require exit zero AND the complete event. Preserve private logs under
# %USERPROFILE%\Setup results, review skips, then restore/discard the VM.
# On failure or timeout do not retry, kill anything, reboot or sign in again.
# No all-users/UAC, sign-in execution, interactive task/consent UI, explicit
# preference deletion, cancellation, power loss or rollback qualification.
# A pre-install refusal leaves the prior state intact without testing rollback.
[CmdletBinding()]
param(
    [switch]$DisposableVm,
    [ValidatePattern('^[0-9a-fA-F]{64}$')][string]$CandidateManifestSha256,
    [ValidatePattern('^[0-9a-fA-F]{64}$')][string]$BaselineManifestSha256,
    [switch]$ExerciseStartup
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-Setup($Condition, [string]$Check) {
    if (!$Condition) { throw "Setup test stopped at $Check. Preserve private evidence and discard the guest." }
}

$account = "KZ QA $([char]0x42F)"
$userDir = "C:\Users\$account"
$local = "$userDir\AppData\Local"
$programs = "$userDir\AppData\Roaming\Microsoft\Windows\Start Menu\Programs"
$menu = "$programs\Kirizen"
$desktop = "$userDir\Desktop"
$desktopLink = "$desktop\Kirizen Capture.lnk"
$data = "$local\Kirizen"
$work = "$userDir\Setup results"
$install = "$local\Programs\Kirizen"
$uninstallKey = 'Microsoft\Windows\CurrentVersion\Uninstall\{CD913B3C-90FD-410E-B9A0-E2AB6366FC7B}_is1'
$registration = "HKCU:\Software\$uninstallKey"
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$payload = @('kirizen.exe','kirizen-settings.exe','kirizen-listener.exe','kirizen-recorder.exe',
    'LICENSE','THIRD_PARTY_NOTICES.txt','USAGE.md')
$fixtures = @{}

function Assert-Directory([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    while ($null -ne $item) {
        Assert-Setup ($item -is [IO.DirectoryInfo] -and
            !($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'ordinary local directory'
        $item = $item.Parent
    }
}

function Get-Digest([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    Assert-Setup ($item -is [IO.FileInfo] -and
        !($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'ordinary file'
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

function Assert-Guest {
    Assert-Setup ($DisposableVm -and $CandidateManifestSha256 -and
        [Environment]::MachineName -eq 'KZ-INNO-QA' -and [Environment]::UserInteractive -and
        [Environment]::Is64BitProcess -and
        [Security.Principal.WindowsIdentity]::GetCurrent().Name -eq "KZ-INNO-QA\$account") 'opt-in and guest identity'
    $machine = Get-CimInstance Win32_ComputerSystem
    $os = Get-CimInstance Win32_OperatingSystem
    Assert-Setup (!$machine.PartOfDomain -and $machine.HypervisorPresent -and
        $machine.Model -in 'Virtual Machine','VMware Virtual Platform','VirtualBox' -and
        $machine.SystemType -eq 'x64-based PC' -and $os.ProductType -eq 1 -and
        [int]$os.BuildNumber -ge 22000 -and $os.WindowsDirectory -eq 'C:\Windows') 'Windows 11 x64 VM'
    Assert-Setup (@(Get-CimInstance Win32_NetworkAdapterConfiguration -Filter 'IPEnabled=True').Count -eq 0) 'no IP adapter'
    $session = [Diagnostics.Process]::GetCurrentProcess().SessionId
    Assert-Setup ($session -gt 0 -and @(Get-Process -Name explorer |
        Where-Object SessionId -EQ $session).Count -gt 0) 'interactive guest desktop'
    # A filtered administrator still has a deny-only Administrators SID.
    $groups = & C:\Windows\System32\whoami.exe /groups /fo csv /nh
    Assert-Setup ($LASTEXITCODE -eq 0 -and ($groups -match '"S-1-16-8192"') -and
        !($groups -match '"S-1-5-32-544"')) 'medium integrity standard account'
    Assert-Setup ($env:USERPROFILE -eq $userDir -and $env:LOCALAPPDATA -eq $local -and
        [Environment]::GetFolderPath('LocalApplicationData') -eq $local -and
        [Environment]::GetFolderPath('Programs') -eq $programs -and
        [Environment]::GetFolderPath('DesktopDirectory') -eq $desktop -and
        [IO.DriveInfo]::new('C').DriveType -eq 'Fixed') 'unredirected profile'
    foreach ($path in $local,$programs,$desktop,"$userDir\Packages") { Assert-Directory $path }
    if (Test-Path -LiteralPath "$local\Programs") { Assert-Directory "$local\Programs" }
    foreach ($path in $work,$data,'HKCU:\Software\Kirizen') {
        Assert-Setup (!(Test-Path -LiteralPath $path)) 'fresh guest'
    }
    foreach ($path in $programs,$desktop) {
        Assert-Setup (@(Get-ChildItem -LiteralPath $path -Filter 'Kirizen*' -Force).Count -eq 0) 'vacant shortcut names'
    }
}

function Read-Package([string]$Version, [string]$Pin) {
    $folder = "$userDir\Packages\$Version"
    Assert-Directory $folder
    $manifest = "$folder\manifest.json"
    Assert-Setup ((Get-Digest $manifest) -eq $Pin) "$Version trusted manifest"
    $reference = Get-Content -LiteralPath $manifest -Encoding UTF8 -Raw | ConvertFrom-Json
    Assert-Setup ($reference.version -ceq $Version -and $reference.platform -ceq 'Windows x64' -and
        $reference.signed -is [bool] -and !$reference.signed -and $reference.public -is [bool] -and !$reference.public -and
        @($reference.payload.PSObject.Properties).Count -eq $payload.Count) "$Version private identity"
    foreach ($file in $payload) {
        Assert-Setup ($reference.payload.$file -cmatch '^[0-9a-f]{64}$') "$Version payload digest"
    }
    $name = "kirizen-$Version-windows-x64-setup.exe"
    $digest = $reference.artifacts.$name
    Assert-Setup ($digest -cmatch '^[0-9a-f]{64}$' -and (Get-Digest "$folder\$name") -eq $digest) "$Version trusted Setup"
    [pscustomobject]@{Version=$Version; Path="$folder\$name"; Digest=$digest; Files=$reference.payload}
}

function Write-Result([string]$Step, [string]$Observation) {
    [ordered]@{utc=[DateTime]::UtcNow.ToString('o'); step=$Step; observed=$Observation} |
        ConvertTo-Json -Compress | Add-Content -LiteralPath "$work\events.jsonl" -Encoding UTF8
}

function Assert-Startup([bool]$Expected) {
    $found = $false
    if (Test-Path -LiteralPath $runKey) {
        $key = Get-Item -LiteralPath $runKey
        foreach ($name in $key.GetValueNames()) {
            $command = $key.GetValue($name, '', 'DoNotExpandEnvironmentNames')
            if ($name -eq 'Kirizen' -or $command -match 'kirizen-listener\.exe') {
                Assert-Setup ($Expected -and $name -ceq 'Kirizen' -and $key.GetValueKind($name) -eq 'String' -and
                    $command -eq ('"{0}\kirizen-listener.exe"' -f $install)) 'quoted startup command'
                $found = $true
            }
        }
    }
    Assert-Setup ($found -eq $Expected) 'startup selection'
}

function Assert-State($Package, [bool]$WithDesktop = $false, [bool]$Startup = $false) {
    Assert-Startup $Startup
    Assert-Setup (@(Get-Process | Where-Object ProcessName -Like 'kirizen*').Count -eq 0) 'no running Kirizen'
    foreach ($path in "HKLM:\Software\$uninstallKey","HKLM:\Software\WOW6432Node\$uninstallKey",
        'C:\Program Files\Kirizen','C:\Program Files (x86)\Kirizen',
        "$([Environment]::GetFolderPath('CommonPrograms'))\Kirizen",
        "$([Environment]::GetFolderPath('CommonDesktopDirectory'))\Kirizen Capture.lnk") {
        Assert-Setup (!(Test-Path -LiteralPath $path)) 'no machine installation'
    }
    foreach ($path in $fixtures.Keys) {
        Assert-Setup ((Get-Digest $path) -eq $fixtures[$path]) 'synthetic data preserved'
    }
    if (!$fixtures.Count) { Assert-Setup (!(Test-Path -LiteralPath $data)) 'untouched user profile' }
    if (!$WithDesktop) { Assert-Setup (!(Test-Path -LiteralPath $desktopLink)) 'desktop shortcut absent' }
    if ($null -eq $Package) {
        foreach ($path in $install,$registration,$menu) {
            Assert-Setup (!(Test-Path -LiteralPath $path)) 'installation absent'
        }
        return
    }
    Assert-Directory $install
    Assert-Directory $menu
    $key = Get-Item -LiteralPath $registration
    $uninstaller = "$install\unins000.exe"
    Assert-Setup ($key.GetValue('DisplayVersion') -ceq $Package.Version -and
        $key.GetValue('Inno Setup: App Path') -eq $install -and
        $key.GetValue('UninstallString') -eq ('"{0}"' -f $uninstaller)) 'per-user registration'
    foreach ($file in $payload) {
        Assert-Setup ((Get-Digest "$install\$file") -eq $Package.Files.$file) "$file installed hash"
    }
    foreach ($file in 'unins000.exe','unins000.dat') { [void](Get-Digest "$install\$file") }
    foreach ($entry in Get-ChildItem -LiteralPath $install -Force) {
        Assert-Setup ($entry.Name -in ($payload + @('unins000.exe','unins000.dat','unins000.msg'))) 'unexpected installed item'
    }
    $links = @("$menu\Kirizen Capture.lnk","$menu\Kirizen Settings.lnk","$menu\Kirizen Recorder.lnk")
    $targets = @('kirizen.exe','kirizen-settings.exe','kirizen-recorder.exe','kirizen.exe')
    if ($WithDesktop) { $links += $desktopLink }
    for ($i = 0; $i -lt $links.Count; $i++) {
        Assert-Setup ((Get-Digest $links[$i]) -eq $key.GetValue("KirizenLink$i")) 'shortcut ownership digest'
        $link = $shell.CreateShortcut($links[$i])
        Assert-Setup ($link.TargetPath -eq "$install\$($targets[$i])" -and !$link.Arguments) 'shortcut target and arguments'
    }
}

function Invoke-Setup([string]$Step, $Package, [string]$Options = '', [string]$Rejection = '') {
    $log = "$work\$Step.log"
    Assert-Setup (!(Test-Path -LiteralPath $log)) 'unused log name'
    $options += " /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=`"$log`""
    if ($null -eq $Package) {
        $exe = "$install\unins000.exe"
        [void](Get-Digest $exe)
    } else {
        $exe = $Package.Path
        Assert-Setup ((Get-Digest $exe) -eq $Package.Digest) 'transaction input'
        $options += ' /SP- /CURRENTUSER /LANG=en'
    }
    $process = Start-Process -FilePath $exe -ArgumentList $options -WorkingDirectory $work -WindowStyle Hidden -PassThru
    [void]$process.Handle
    Assert-Setup ($process.WaitForExit(180000)) "$Step timeout"
    Write-Result $Step "exit $($process.ExitCode)"
    if ($Rejection) {
        Assert-Setup ($process.ExitCode -eq 7 -and
            (Select-String -LiteralPath $log -Pattern $Rejection -SimpleMatch -Quiet)) "$Step pre-install rejection"
    } else {
        Assert-Setup ($process.ExitCode -eq 0) "$Step exit"
        if ($null -eq $Package) {
            # A temporary uninstaller can finish removing its original image
            # just after the process that launched it exits.
            $timer = [Diagnostics.Stopwatch]::StartNew()
            while ((Test-Path -LiteralPath $install) -and $timer.ElapsedMilliseconds -lt 10000) {
                Start-Sleep -Milliseconds 100
            }
        }
    }
}

function New-Fixtures {
    $history = "$data\Kirizen-History-v1"
    [void](New-Item -ItemType Directory -Path $data)
    [void](New-Item -ItemType Directory -Path $history)
    $settings = "version=1`nlanguage=english`ntheme=dark`naccent=14796c`naction=ask`nmodifiers=3`nkey=119`n" +
        "resident=false`ntray=false`nhints=true`nnotifications=false`nanimations=false`nsound=false`ndirectory=`nhistory=false`n"
    $recorder = "version=1`nformat=0`nmp4=0,2,1,0`ngif=1,1,0,1`nsystem=`npreferred_mic=`ngain=3,3`ncursor=0`ncountdown=1`npause=3`nstop=4`n"
    [IO.File]::WriteAllText("$data\settings.ini", $settings)
    [IO.File]::WriteAllText("$data\recorder.ini", $recorder)
    $png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='
    [IO.File]::WriteAllBytes("$history\fixture.png", [Convert]::FromBase64String($png))
    [IO.File]::WriteAllBytes("$work\export.png", [Convert]::FromBase64String($png))
    # A sentinel tests retention only, without invoking the recorder.
    [IO.File]::WriteAllText("$work\recording.mp4", 'synthetic retention fixture')
    foreach ($path in "$data\settings.ini","$data\recorder.ini","$history\fixture.png","$work\export.png","$work\recording.mp4") {
        $fixtures[$path] = Get-Digest $path
    }
}

function Test-BusySettings {
    $app = Start-Process -FilePath "$menu\Kirizen Settings.lnk" -PassThru
    Assert-Setup ($app.MainModule.FileName -eq "$install\kirizen-settings.exe") 'Settings launch identity'
    $title = "Kirizen  $([char]0xB7)  Settings"
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 100
            $app.Refresh()
        } until ($app.HasExited -or $app.MainWindowTitle -ceq $title -or $timer.ElapsedMilliseconds -gt 15000)
        Assert-Setup (!$app.HasExited -and $app.MainWindowTitle -ceq $title -and $app.Responding) 'Settings window'
        Invoke-Setup 'busy' $candidate -Rejection 'Finish recording'
        $app.Refresh()
        Assert-Setup (!$app.HasExited -and $app.MainWindowTitle -ceq $title -and $app.Responding) 'Settings survived refusal'
    } finally {
        if (!$app.HasExited) {
            Assert-Setup ($app.CloseMainWindow() -and $app.WaitForExit(10000)) 'Settings clean close'
        }
    }
    Assert-Setup ($app.ExitCode -eq 0) 'Settings clean exit'
}

Assert-Guest
Assert-State $null
$candidate = Read-Package '0.1.0' $CandidateManifestSha256
if ($BaselineManifestSha256) {
    $baseline = Read-Package '0.0.9' $BaselineManifestSha256
    Assert-Setup (@($payload | Where-Object { $baseline.Files.$_ -ne $candidate.Files.$_ }).Count -gt 0) 'distinct upgrade payload'
}
$shell = New-Object -ComObject WScript.Shell
[void](New-Item -ItemType Directory -Path $work)
Write-Result 'preflight' "Windows $([Environment]::OSVersion.Version), standard user, $CandidateManifestSha256 $BaselineManifestSha256"
$blocked = "$work\Occupied folder"
[void](New-Item -ItemType Directory -Path $blocked)
[IO.File]::WriteAllText("$blocked\kirizen.portable", 'keep')
$marker = Get-Digest "$blocked\kirizen.portable"
Invoke-Setup 'occupied' $candidate "/DIR=`"$blocked`"" 'Choose an empty local folder'
Assert-State $null
Assert-Setup ((Get-Digest "$blocked\kirizen.portable") -eq $marker -and
    @(Get-ChildItem -LiteralPath $blocked -Force).Count -eq 1) 'occupied folder untouched'

Invoke-Setup 'fresh' $candidate
Assert-State $candidate
New-Fixtures
Test-BusySettings
Assert-State $candidate
Write-Result 'fresh' 'default path and tasks, verified payload and links, busy refusal, responsive Settings'

# Quarantine only known, just-verified files, never delete personal content.
Move-Item -LiteralPath "$install\kirizen-recorder.exe" -Destination "$work\missing-recorder.exe"
Move-Item -LiteralPath "$menu\Kirizen Recorder.lnk" -Destination "$work\missing-recorder.lnk"
Invoke-Setup 'reinstall' $candidate '/TASKS="desktopicon"'
Assert-State $candidate $true
Invoke-Setup 'deselect' $candidate '/TASKS=""'
Assert-State $candidate
Invoke-Setup 'remove' $null
Assert-State $null
Write-Result 'remove' 'repaired payload and shortcut, selected then removed desktop link, retained user data'

$install = "$work\Custom folder $([char]0x42F)"
Assert-State $null
$tasks = 'desktopicon'
if ($ExerciseStartup) { $tasks += ',startup' }
else { Write-Result 'startup' 'skipped registration, no explicit opt-in' }
$first = $candidate
if ($BaselineManifestSha256) { $first = $baseline }
Invoke-Setup 'custom' $first "/DIR=`"$install`" /TASKS=`"$tasks`""
Assert-State $first $true $ExerciseStartup.IsPresent
if ($BaselineManifestSha256) {
    Invoke-Setup 'upgrade' $candidate
    Assert-State $candidate $true $ExerciseStartup.IsPresent
    Invoke-Setup 'downgrade' $baseline -Rejection 'Cannot replace a newer'
    Assert-State $candidate $true $ExerciseStartup.IsPresent
    Write-Result 'upgrade' 'changed payload, migrated tasks and custom path, downgrade refused with candidate intact'
} else {
    Write-Result 'upgrade' 'skipped upgrade and downgrade, no pinned baseline'
}
Invoke-Setup 'remove-custom' $null
Assert-State $null
Write-Result 'complete' "verified custom removal, user data retained, startup exercised=$ExerciseStartup, upgrade exercised=$([bool]$BaselineManifestSha256)"
