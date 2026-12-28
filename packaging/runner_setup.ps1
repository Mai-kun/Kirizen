# Lead-only per-user lifecycle on a disposable GitHub-hosted Windows runner
# or explicitly authorized Windows 11 host. Use pwsh 7 x64.
# Supply RUNNER_ENVIRONMENT from the runner.environment context. The caller
# must independently pin the baseline installer and candidate manifest.
# The host route includes a test-only backport of the helper. It does not qualify
# interactive consent, a standard-user token, or any OS other than the runner.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Baseline,
    [Parameter(Mandatory)][string]$Candidate,
    [Parameter(Mandatory)][string]$Manifest,
    [switch]$AuthorizedHost,
    [string]$BridgeLog,
    [string]$CurrentLog,
    [string]$HostConsent
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-Lifecycle([bool]$Condition, [string]$Check) {
    if (!$Condition) { throw "Inno lifecycle failed at $Check. Check the reported fixture directory before cleanup." }
}

Assert-Lifecycle ($IsWindows -and [Environment]::Is64BitProcess) 'Windows x64'
if ($AuthorizedHost) {
    Assert-Lifecycle ($HostConsent -ceq 'Temporary Kirizen 0.1.6 setup lifecycle with interruption' -and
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
$expectedVersion = if ($AuthorizedHost) { '0.1.6' } else { '0.1.1' }
$digest = $reference.artifacts."kirizen-$expectedVersion-windows-x64-setup.exe"
Assert-Lifecycle ($reference.version -ceq $expectedVersion -and $reference.platform -ceq 'Windows x64' -and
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
    if ($Version -ceq $expectedVersion) {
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
        if (Test-Path -LiteralPath $lease) {
            Assert-Lifecycle ((Get-Digest $lease) -eq $originalLease) 'fixture lease'
            Remove-Item -LiteralPath $lease
        }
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

function New-TestIntent([string]$Step) {
    Assert-Absent $intent
    Assert-Lifecycle ((Get-Digest $Bridge) -eq $bridgeDigest) 'original bridge'
    foreach ($path in $inputs.Keys) {
        Assert-Lifecycle ((Get-Digest $path) -eq $inputs[$path]) 'verified journal input'
    }
    $worker = Start-Process -FilePath $Bridge -Environment @{
        LOCALAPPDATA=$sandbox; KZ_CRASH_DIR=$install; KZ_KILL_AT='intent'
    } -WindowStyle Hidden -PassThru -WorkingDirectory $work -ArgumentList "--exact $crash" -RedirectStandardOutput "$work\$Step.out" -RedirectStandardError "$work\$Step.err"
    [void]$worker.Handle
    Assert-Lifecycle ($worker.WaitForExit(30000) -and $worker.ExitCode -eq 87) 'intent interruption'
    Assert-Lifecycle ((Get-Digest $intent) -eq $intentDigest) 'authenticated journal bytes'
}

function Assert-BaselineIntegration {
    Assert-Lifecycle ((Get-Digest "$install\unins000.exe") -eq $baselineUninstall -and
        (Get-Digest "$install\unins000.dat") -eq $baselineData) 'unchanged 0.1.1 uninstaller and data'
    Assert-Lifecycle ($baselineLinks.Count -eq 3) 'baseline Start Menu inventory'
    foreach ($link in $baselineLinks.Keys) {
        Assert-Lifecycle ((Get-Digest $link) -eq $baselineLinks[$link]) 'unchanged baseline shortcut'
    }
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
    Assert-Lifecycle ((Get-Digest $Baseline) -eq '531bf1fd8a6fd100ca1066d875186d601fdb163aa92ed8e6b50bf3a5f5968825') '0.1.1 Inno reference'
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
    # The helper harness reads only test inputs. Only headless retirement may launch production Settings.
    $inventory = Split-Path -Parent $Candidate
    $build = Get-Content -LiteralPath $BridgeLog -Raw
    Assert-Lifecycle ((Get-Command Start-Process).Parameters.ContainsKey('Environment') -and
        $build.Contains('kirizen v0.1.1') -and $build.Contains('bridge')) 'isolated environment and baseline build'
    $matcher = [regex]::Matches($build,'Executable unittests src[\\/]lib.rs \((target[\\/]release[\\/](?:deps|build[\\/]kirizen[\\/][a-f0-9]{16}[\\/]out)[\\/]kirizen-[a-f0-9]{16}\.exe)\)')
    Assert-Lifecycle ($matcher.Count -eq 1) 'managed library harness'
    $Bridge = (Get-Item -LiteralPath $matcher[0].Groups[1].Value).FullName
    Assert-Lifecycle (!$env:KZ_KILL_AT -and !$env:KZ_CRASH_DIR -and
        (Get-Item -LiteralPath $Bridge).Length -le 32MB) 'clean test process'
    $bridgeDigest = Get-Digest $Bridge
    $probe = 'updates::delivery::qualification::settings_parent'
    $tests = & $Bridge --exact $probe --list
    Assert-Lifecycle ($LASTEXITCODE -eq 0 -and $tests -ccontains "${probe}: test") 'identified test-only entry point'
    $currentBuild = Get-Content -LiteralPath $CurrentLog -Raw
    $matcher = [regex]::Matches($currentBuild,'Running unittests src[\\/]lib.rs \((target[\\/]release[\\/](?:deps|build[\\/]kirizen[\\/][a-f0-9]{16}[\\/]out)[\\/]kirizen-[a-f0-9]{16}\.exe)\)')
    Assert-Lifecycle ($matcher.Count -eq 1 -and $currentBuild.Contains("kirizen v$expectedVersion")) 'current library harness'
    $current = (Get-Item -LiteralPath $matcher[0].Groups[1].Value).FullName
    $currentDigest = Get-Digest $current
    $tests = & $current --exact $probe --list
    Assert-Lifecycle ($LASTEXITCODE -eq 0 -and $tests -ccontains ($probe + ': test') -and
        (Get-Item -LiteralPath $current).Length -le 32MB -and $currentDigest -ne $bridgeDigest) 'current parent'
    $crash = 'updates::delivery::qualification::crash_worker'
    $tests = & $Bridge --exact $crash --list
    Assert-Lifecycle ($LASTEXITCODE -eq 0 -and $tests -ccontains ($crash + ': test')) 'identified interruption entry point'
    $pub = [IO.File]::ReadAllBytes("$inventory\TEST-ONLY.der")
    Assert-Lifecycle ($pub.Length -eq 44 -and
        (Get-Digest "$inventory\TEST-ONLY.der") -eq (Get-Digest "$PSScriptRoot\..\target\final016\TEST-ONLY.der") -and
        (Get-Digest "$inventory\TEST-ONLY.der") -ne (Get-Digest "$PSScriptRoot\..\src\release-1.der")) 'test key'
    foreach ($item in 'update.json','update.json.sig') { [void](Get-Digest "$inventory\$item") }
    $stopTool = (Get-Command python.exe -CommandType Application | Select-Object -First 1).Source
    $stopScript = "$PSScriptRoot\stop_setup.py"
    $stopDigest = Get-Digest $stopScript
    $interruptionArgs = @($HostConsent, $sessionName, $Candidate, $digest.ToLowerInvariant(),
        $reference.payload.'kirizen.exe', $reference.payload.'kirizen-settings.exe')
    & $stopTool -I -B $stopScript --preflight @interruptionArgs
    Assert-Lifecycle ($LASTEXITCODE -eq 0) 'interruption harness preflight'
    [void](New-Item -ItemType Directory -Path $work)
    Write-Host "Temporary host test $sessionName"
    Invoke-Transaction 'baseline' $Baseline
    Assert-Installed '0.1.1' $false
    $baselineInventory = Get-Content -LiteralPath "$PSScriptRoot\..\docs\research\release_0_1_1\manifest.json" -Raw | ConvertFrom-Json
    foreach ($name in $payload) {
        Assert-Lifecycle ((Get-Digest "$install\$name") -eq $baselineInventory.payload.$name) "0.1.1 $name"
    }
    $sentinel = Join-Path $install 'synthetic-user-file.txt'
    Assert-Absent $sentinel
    [IO.File]::WriteAllText($sentinel, $sessionName)
    $fixtures[$sentinel] = Get-Digest $sentinel
    # The immutable 0.1.1 client lacks installed upgrades and a lease file.
    # Supply the current helper built for that version and a stable lease,
    # leaving the registered app directory and all other payloads intact.
    $lease = "$install\kirizen.installed"
    Assert-Absent $lease
    Copy-Item -LiteralPath "$install\LICENSE" -Destination $lease
    $originalLease = Get-Digest $lease
    $harness = "$install\kirizen-settings.exe"
    $inputs = @{}
    foreach ($name in 'fixture.pub','update.json','update.json.sig','package') {
        $path = "$install\$name"
        Assert-Absent $path
        if ($name -eq 'fixture.pub') {
            [IO.File]::WriteAllBytes($path, $pub[12..43])
        } elseif ($name -eq 'package') {
            Copy-Item -LiteralPath $Candidate -Destination $path
        } else {
            Copy-Item -LiteralPath "$inventory\$name" -Destination $path
        }
        $inputs[$path] = Get-Digest $path
    }
    $oldRecorder = "$work\original-recorder.exe"
    $recorder = "$install\kirizen-recorder.exe"
    Copy-Item -LiteralPath $recorder -Destination $oldRecorder
    $oldDigest = Get-Digest $recorder
    Assert-Lifecycle ($oldDigest -eq (Get-Digest $oldRecorder) -and
        $oldDigest -ne $reference.payload.'kirizen-recorder.exe') 'distinct older recorder'
    $baselineUninstall = Get-Digest "$install\unins000.exe"
    $baselineData = Get-Digest "$install\unins000.dat"
    $sandbox = Join-Path $work 'private'
    [void](New-Item -ItemType Directory -Path $sandbox)
    $intent = "$install\.kirizen-pending-v1"
    # Independent byte oracle for the recovery intent. The test bridge also
    # authenticates the metadata, signature and exact package before exit 87.
    $meta = [IO.File]::ReadAllBytes("$install\update.json")
    $signature = [IO.File]::ReadAllBytes("$install\update.json.sig")
    Assert-Lifecycle ($signature.Length -eq 64 -and $meta.Length -le 2MB -and
        $inputs["$install\package"] -eq $digest) 'signed input sizes and package'
    $hasher = [Security.Cryptography.IncrementalHash]::CreateHash([Security.Cryptography.HashAlgorithmName]::SHA256)
    try {
        $hasher.AppendData([BitConverter]::GetBytes([uint32]$meta.Length))
        $hasher.AppendData($signature)
        $hasher.AppendData($meta)
        $hasher.AppendData([IO.File]::ReadAllBytes("$install\package"))
        $intentDigest = [Convert]::ToHexString($hasher.GetHashAndReset())
    } finally { $hasher.Dispose() }
    $baselineLinks = @{}
    foreach ($link in Get-ChildItem -LiteralPath $menu -Filter '*.lnk') {
        $baselineLinks[$link.FullName] = Get-Digest $link.FullName
    }
    Assert-Installed '0.1.1' $false
    Assert-LocalFolder $install
    Assert-Lifecycle ((Get-Digest $stopScript) -eq $stopDigest) 'verified interruption driver'
    $oldCapture = "$work\original-capture.exe"
    Copy-Item -LiteralPath "$install\kirizen.exe" -Destination $oldCapture
    Assert-Lifecycle ((Get-Digest $oldCapture) -eq $baselineInventory.payload.'kirizen.exe') 'original capture'
    try {
        Move-Item -LiteralPath $harness -Destination "$work\original-settings.exe"
        Copy-Item -LiteralPath $Bridge -Destination $harness
        Assert-Lifecycle ((Get-Digest $harness) -eq $bridgeDigest) 'pinned harness'
        $parent = Start-Process -Environment @{LOCALAPPDATA=$sandbox} -FilePath $harness -WindowStyle Hidden -PassThru -WorkingDirectory $work -ArgumentList '--exact updates::delivery::qualification::settings_parent' -RedirectStandardOutput "$work\parent.out" -RedirectStandardError "$work\parent.err"
        [void]$parent.Handle
        Assert-Lifecycle ($parent.WaitForExit(120000) -and $parent.ExitCode -eq 0 -and
            (Select-String -LiteralPath "$work\parent.out" -SimpleMatch -Pattern '1 passed' -Quiet)) 'pipe acknowledgement'
        $clock = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 250
            $ready = (Test-Path -LiteralPath $registration) -and (Get-Item -LiteralPath $registration).GetValue('DisplayVersion') -ceq $expectedVersion -and
                !(Test-Path -LiteralPath "$install\.kirizen-pending-v1") -and
                @(Get-Process -Name 'kirizen-settings' -ErrorAction SilentlyContinue).Count -eq 0 -and
                @(Get-ChildItem -LiteralPath $install -Filter '.kirizen-*.exe' -Force).Count -eq 0
        } until ($ready -or $clock.ElapsedMilliseconds -gt 120000)
        Assert-Lifecycle $ready 'authenticated install completion'
    } catch {
        # Restore the real baseline Settings only if no helper or installer
        # can still be writing. Never replace an unrelated or new executable.
        Assert-Scope
        $active = @(Get-Process | Where-Object { $_.ProcessName -like '.kirizen-*' })
        if (!$active.Count -and !(Test-Path -LiteralPath "$install\.kirizen-pending-v1") -and
            !(Get-ChildItem -LiteralPath $install -Filter '.kirizen-*.exe' -Force) -and
            (Get-Digest $harness) -eq $bridgeDigest -and
            (Get-Digest "$install\unins000.exe") -eq $baselineUninstall) {
            Assert-Installed '0.1.1' $false
            Assert-BaselineIntegration
            Copy-Item -LiteralPath "$work\original-settings.exe" -Destination $harness -Force
            foreach ($path in $inputs.Keys) {
                Assert-Lifecycle ((Get-Digest $path) -eq $inputs[$path]) 'fixture input'
                Remove-Item -LiteralPath $path
            }
            Invoke-Removal 'remove-refused' -Sentinel
        }
        throw
    }
    Assert-Installed $expectedVersion $false
    Assert-BaselineIntegration
    Write-Host 'PASS confirmed helper upgrade, complete payload, unchanged original uninstall pair and shortcuts'
    # Stop an isolated backport process at the durable intent. Reconstruct
    # a mixed member boundary in this registered test directory only. Do
    # not kill Inno while it may be changing registrations or shortcuts.
    New-TestIntent 'crash'
    Assert-Installed $expectedVersion $false
    Assert-Lifecycle ((Get-Digest $oldRecorder) -eq $oldDigest -and
        (Get-Digest $current) -eq $currentDigest) 'replay inputs'
    Copy-Item -LiteralPath $oldRecorder -Destination $recorder -Force
    Copy-Item -LiteralPath $current -Destination $harness -Force
    Assert-Lifecycle ((Get-Digest $recorder) -eq $oldDigest -and
        (Get-Digest $harness) -eq $currentDigest) 'mixed fixture'
    Assert-Lifecycle ((Get-Digest $oldCapture) -eq $baselineInventory.payload.'kirizen.exe') 'verified replay capture'
    Copy-Item -LiteralPath $oldCapture -Destination "$install\kirizen.exe" -Force
    # Hold the current recovery harness without delete sharing. The driver
    # starts only the pinned Setup, suspended, in a new private job. It
    # stops this job only at the exact pre-registration file boundary.
    $probeExit = -1
    try {
        & $stopTool -I -B $stopScript @interruptionArgs --intent $intentDigest --parent $currentDigest
        $probeExit = $LASTEXITCODE
    } catch { Write-Warning 'Interruption driver reported an error. Checking its private job evidence.' }
    $interrupted = $false
    if (Test-Path -LiteralPath "$work\interrupt.json") {
        $boundary = Get-Content -LiteralPath "$work\interrupt.json" -Raw | ConvertFrom-Json
        Assert-Lifecycle ($boundary.quiescent -and $boundary.candidate -eq $digest -and
            $boundary.intent -eq $intentDigest) 'interruption job quiesced'
        $interrupted = $probeExit -eq 0 -and $boundary.interrupted -eq $true
    } else {
        # A failure before CreateProcess cannot leave an installer running.
        Assert-Absent "$work\interrupt-launching"
    }
    Assert-Scope
    Assert-BaselineIntegration
    $stages = @(Get-ChildItem -LiteralPath $install -Filter '.kirizen-stage-*.tmp' -Force)
    Assert-Lifecycle ((Get-Item -LiteralPath $registration).GetValue('DisplayVersion') -ceq $expectedVersion -and
        (Get-Digest $lease) -eq $originalLease -and (Get-Digest $intent) -eq $intentDigest -and
        (Get-Digest $recorder) -eq $oldDigest -and (Get-Digest $harness) -eq $currentDigest -and
        $stages.Count -eq [int]$interrupted) 'interrupted fixture and original intent'
    foreach ($name in 'LICENSE','USAGE.md','THIRD_PARTY_NOTICES.txt','kirizen-listener.exe') {
        Assert-Lifecycle ((Get-Digest "$install\$name") -eq $reference.payload.$name) "unchanged $name"
    }
    $capture = Get-Digest "$install\kirizen.exe"
    if ($interrupted) {
        Assert-Lifecycle ($boundary.candidate -eq $digest -and
            $boundary.launcher -in $boundary.job_pids -and $boundary.creation_time -gt 0 -and
            $boundary.exit_code -eq 87 -and $boundary.stage_retained -and
            $stages[0].Name -ceq $boundary.stage -and
            (Get-Digest $stages[0].FullName) -eq $reference.payload.'kirizen-settings.exe' -and
            $boundary.settings -eq $currentDigest -and
            $boundary.staged_settings -eq $reference.payload.'kirizen-settings.exe' -and
            $capture -eq $reference.payload.'kirizen.exe' -and $boundary.capture -eq $capture) 'real mixed Setup boundary'
        Write-Host "PASS interrupted Setup job with $(@($boundary.job_pids).Count) process(es), new Capture, intact recovery entry, old recorder and unchanged shortcuts"
    } else {
        Assert-Lifecycle ($capture -in @($reference.payload.'kirizen.exe', $baselineInventory.payload.'kirizen.exe')) 'recognized payload on missed boundary'
        Write-Warning 'Setup exited before the verified stop. Continue recovery and removal before failing this profile.'
    }
    # No journal or executable changes between interruption and startup.
    $parent = Start-Process -Environment @{LOCALAPPDATA=$sandbox} -FilePath $harness -WindowStyle Hidden -PassThru -WorkingDirectory $work -ArgumentList "--exact $probe" -RedirectStandardOutput "$work\replay.out" -RedirectStandardError "$work\replay.err"
    [void]$parent.Handle
    Assert-Lifecycle ($parent.WaitForExit(120000) -and $parent.ExitCode -eq 0 -and
        (Select-String -LiteralPath "$work\replay.out" -SimpleMatch -Pattern '1 passed' -Quiet)) 'recovery startup'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (((Test-Path -LiteralPath $intent) -or
            @(Get-ChildItem -LiteralPath $install -Filter '.kirizen-*.exe' -Force).Count -ne 0 -or
            @(Get-Process -Name 'kirizen-settings' -ErrorAction SilentlyContinue).Count -ne 0) -and
            $clock.ElapsedMilliseconds -lt 120000) {
        Start-Sleep -Milliseconds 250
    }
    Assert-Absent $intent
    Assert-Installed $expectedVersion $false
    Assert-BaselineIntegration
    Assert-Lifecycle (@(Get-ChildItem -LiteralPath $install -Filter '.kirizen-*.exe' -Force).Count -eq 0) 'replay helper retired'
    Write-Host 'PASS terminated journal writer, mixed recorder, Settings startup, repair and all installed hashes'
    if ($interrupted) {
        Assert-Lifecycle ((Get-Digest $stopScript) -eq $stopDigest) 'verified stage driver'
        & $stopTool -I -B $stopScript @interruptionArgs --retire
        Assert-Lifecycle ($LASTEXITCODE -eq 0) 'original scratch file preserved across replay'
    }
    foreach ($path in $inputs.Keys) {
        Assert-Lifecycle ((Get-Digest $path) -eq $inputs[$path]) 'fixture input'
        Remove-Item -LiteralPath $path
    }
    Write-Host 'PASS helper acknowledgement, signed Setup, completion and helper cleanup'
    Assert-Installed $expectedVersion $false
    Assert-BaselineIntegration
    Assert-Lifecycle ((Get-Digest "$install\kirizen.installed") -eq $reference.payload.LICENSE) 'installed lease marker'
    Invoke-Removal 'remove-upgrade' -Sentinel
    Assert-Lifecycle $interrupted 'required Setup interruption observed'
    Write-Host 'PASS per-user 0.1.1 install, upgrade, shortcut checks, removal and preserved sentinel'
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
