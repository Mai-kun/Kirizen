# Windows PowerShell 5.1, offline throwaway guest only. See LIFECYCLE.md.
# Keep source ASCII so Windows PowerShell needs no source encoding override.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$BaselineManifestSha256,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$CandidateManifestSha256,
    [switch]$DisposableVm
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-Lifecycle($Condition, [string]$Check) {
    if (!$Condition) { throw "Lifecycle stopped at $Check. Preserve private logs and discard the guest." }
}

# Require a purpose-built guest even when the caller supplied the consent flag.
$account = "KZ QA $([char]0x42F)"
$homeDir = "C:\Users\$account"
$local = "$homeDir\AppData\Local"
$menu = "$homeDir\AppData\Roaming\Microsoft\Windows\Start Menu\Programs"
$desktop = "$homeDir\Desktop"
$install = "$local\Programs\Kirizen"
$data = "$local\Kirizen"
$work = "$homeDir\Lifecycle results"
$markers = 'HKCU:\Software\Kirizen\Installer'
$family = '{8A638FAA-BA72-490B-BD21-2ED9095FA0C8}'
$payload = @('kirizen.exe','kirizen-settings.exe','kirizen-listener.exe','kirizen-recorder.exe',
    'LICENSE','THIRD_PARTY_NOTICES.txt','USAGE.md')
$links = @{
    'Kirizen Capture.lnk' = 'kirizen.exe'
    'Kirizen Settings.lnk' = 'kirizen-settings.exe'
    'Kirizen Recorder.lnk' = 'kirizen-recorder.exe'
}

function Assert-Guest {
    Assert-Lifecycle ($DisposableVm -and [Environment]::MachineName -eq 'KZ-MSI-QA' -and
        [Environment]::UserInteractive -and [Environment]::Is64BitProcess -and
        [Security.Principal.WindowsIdentity]::GetCurrent().Name -eq "KZ-MSI-QA\$account") 'guest identity'
    $machine = Get-CimInstance Win32_ComputerSystem
    $os = Get-CimInstance Win32_OperatingSystem
    Assert-Lifecycle (!$machine.PartOfDomain -and $machine.HypervisorPresent -and
        $machine.Model -in 'Virtual Machine','VMware Virtual Platform','VirtualBox' -and
        $machine.SystemType -eq 'x64-based PC' -and $os.ProductType -eq 1 -and
        [int]$os.BuildNumber -ge 22000 -and $os.WindowsDirectory -eq 'C:\Windows') 'offline Windows 11 x64 VM'
    Assert-Lifecycle (@(Get-CimInstance Win32_NetworkAdapterConfiguration -Filter 'IPEnabled=True').Count -eq 0) 'no IP adapter'
    # A filtered administrator still has a deny-only Administrators SID.
    $groups = & C:\Windows\System32\whoami.exe /groups /fo csv /nh
    Assert-Lifecycle ($LASTEXITCODE -eq 0 -and ($groups -match '"S-1-16-8192"') -and
        !($groups -match '"S-1-5-32-544"')) 'medium integrity standard account'
    Assert-Lifecycle ($env:USERPROFILE -eq $homeDir -and $env:LOCALAPPDATA -eq $local -and
        [Environment]::GetFolderPath('LocalApplicationData') -eq $local -and
        [Environment]::GetFolderPath('Programs') -eq $menu -and
        [Environment]::GetFolderPath('DesktopDirectory') -eq $desktop -and
        [IO.DriveInfo]::new('C').DriveType -eq 'Fixed') 'unredirected profile'
    foreach ($directory in $local,$menu,$desktop,"$homeDir\Packages") {
        $item = Get-Item -LiteralPath $directory -Force
        while ($null -ne $item) {
            Assert-Lifecycle ($item -is [IO.DirectoryInfo] -and !($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'ordinary profile directories'
            $item = $item.Parent
        }
    }
    if (Test-Path -LiteralPath "$local\Programs") {
        $parent = Get-Item -LiteralPath "$local\Programs" -Force
        Assert-Lifecycle ($parent.PSIsContainer -and !($parent.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'trusted Programs folder'
    }
    foreach ($path in $work,$data,'HKCU:\Software\Kirizen') {
        Assert-Lifecycle (!(Test-Path -LiteralPath $path)) 'fresh guest'
    }
    foreach ($directory in $menu,$desktop,[Environment]::GetFolderPath('CommonPrograms'),
        [Environment]::GetFolderPath('CommonDesktopDirectory')) {
        Assert-Lifecycle (@(Get-ChildItem -LiteralPath $directory -Filter 'Kirizen*' -Force).Count -eq 0) 'vacant shortcut names'
    }
    Assert-Lifecycle (@(Get-Process | Where-Object ProcessName -Like 'kirizen*').Count -eq 0) 'no running Kirizen'
}

function Test-StartupConflict([string]$Name, [string]$Command) {
    $Name -eq 'Kirizen' -or $Command -match 'kirizen-listener\.exe'
}

function Assert-NoStartup {
    # Read only. Refuse even a stale command pointing to a missing executable.
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    if (Test-Path -LiteralPath $key) {
        $run = Get-Item -LiteralPath $key
        foreach ($name in $run.GetValueNames()) {
            $command = $run.GetValue($name, '', 'DoNotExpandEnvironmentNames')
            Assert-Lifecycle (!(Test-StartupConflict $name $command)) 'startup ownership'
        }
    }
}

function Get-Digest([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    Assert-Lifecycle (!$item.PSIsContainer -and !($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'ordinary file'
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

function Read-Package([string]$Version, [string]$Pin, [string]$Code) {
    $folder = "$homeDir\Packages\$Version"
    $directory = Get-Item -LiteralPath $folder -Force
    Assert-Lifecycle ($directory.PSIsContainer -and !($directory.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'local input'
    $manifest = "$folder\manifest.json"
    Assert-Lifecycle ((Get-Digest $manifest) -eq $Pin) "$Version trusted manifest"
    $reference = Get-Content -LiteralPath $manifest -Encoding UTF8 -Raw | ConvertFrom-Json
    Assert-Lifecycle ($reference.version -ceq $Version -and $reference.platform -ceq 'Windows x64' -and
        $reference.signed -is [bool] -and !$reference.signed -and $reference.public -is [bool] -and !$reference.public -and
        @($reference.payload.PSObject.Properties).Count -eq $payload.Count) "$Version private identity"
    foreach ($file in $payload) {
        Assert-Lifecycle ($reference.payload.$file -cmatch '^[0-9a-f]{64}$') "$Version payload digest"
    }
    $name = "kirizen-$Version-windows-x64.msi"
    $digest = $reference.artifacts.$name
    Assert-Lifecycle ($digest -cmatch '^[0-9a-f]{64}$' -and (Get-Digest "$folder\$name") -eq $digest) "$Version trusted MSI"
    [pscustomobject]@{Version=$Version; Code=$Code; Path="$folder\$name"; Digest=$digest; Files=$reference.payload}
}

function Assert-Files([string]$Directory, $Package) {
    $item = Get-Item -LiteralPath $Directory -Force
    Assert-Lifecycle ($item.PSIsContainer -and !($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'payload directory'
    foreach ($file in $payload) {
        Assert-Lifecycle ((Get-Digest "$Directory\$file") -eq $Package.Files.$file) "$file installed hash"
    }
}

function Assert-Link([string]$Path, [string]$Target) {
    $item = Get-Item -LiteralPath $Path -Force
    Assert-Lifecycle (!$item.PSIsContainer -and !($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'ordinary link'
    $link = $shell.CreateShortcut($Path)
    Assert-Lifecycle ($link.TargetPath -eq "$install\$Target" -and !$link.Arguments -and
        $link.WorkingDirectory.TrimEnd('\') -eq $install) 'shortcut target, arguments and working directory'
}

function Assert-State($Package, [bool]$WithDesktop = $false) {
    Assert-NoStartup
    foreach ($file in $fixtures.Keys) {
        Assert-Lifecycle ((Get-Digest $file) -eq $fixtures[$file]) 'settings and history preservation'
    }
    $present = $null -ne $Package
    $products = $installer.RelatedProducts($family)
    Assert-Lifecycle ($products.Count -eq [int]$present) 'family registration count'
    foreach ($known in $old,$new) {
        $expected = if ($present -and $Package.Code -eq $known.Code) { 5 } else { -1 }
        Assert-Lifecycle ($installer.ProductState($known.Code) -eq $expected) 'MSI registration'
    }
    if (!$present) {
        foreach ($path in $install,$markers,"$desktop\Kirizen Capture.lnk") {
            Assert-Lifecycle (!(Test-Path -LiteralPath $path)) 'removed installation'
        }
        foreach ($name in $links.Keys) {
            Assert-Lifecycle (!(Test-Path -LiteralPath "$menu\$name")) 'removed menu link'
        }
        return
    }
    Assert-Lifecycle ($installer.ProductInfo($Package.Code, 'VersionString') -eq $Package.Version) 'registered version'
    Assert-Files $install $Package
    Assert-Lifecycle (@(Get-ChildItem -LiteralPath $install -Force).Count -eq $payload.Count) 'exact installed file set'
    foreach ($name in $links.Keys) { Assert-Link "$menu\$name" $links[$name] }
    $key = Get-Item -LiteralPath $markers
    Assert-Lifecycle ($key.GetValue('Installed') -eq $Package.Version) 'HKCU version marker'
    $link = "$desktop\Kirizen Capture.lnk"
    if ($WithDesktop) {
        Assert-Link $link 'kirizen.exe'
        Assert-Lifecycle ($key.GetValue('Desktop') -eq 1) 'desktop opt-in marker'
    } else {
        Assert-Lifecycle (!(Test-Path -LiteralPath $link) -and $null -eq $key.GetValue('Desktop')) 'desktop default off'
    }
}

function Write-Result([string]$Step, [string]$Observation) {
    $row = [ordered]@{utc=[DateTime]::UtcNow.ToString('o'); step=$Step; observed=$Observation}
    $row | ConvertTo-Json -Compress | Add-Content -LiteralPath "$work\events.jsonl" -Encoding UTF8
}

function Invoke-Transaction([string]$Step, $Package, [string]$Action = '/i', [string]$Option = '',
                            [int[]]$Expected = @(0), [string[]]$Patterns = @()) {
    Assert-NoStartup
    Assert-Lifecycle ((Get-Digest $Package.Path) -eq $Package.Digest) 'transaction input'
    $log = "$work\$Step.log"
    $arguments = "$Action `"$($Package.Path)`" /qn /norestart /L*V! `"$log`" $Option"
    $process = Start-Process -FilePath C:\Windows\System32\msiexec.exe -ArgumentList $arguments -PassThru
    [void]$process.Handle
    Assert-Lifecycle ($process.WaitForExit(180000)) "$Step timeout"
    Write-Result $Step "msiexec exit $($process.ExitCode)"
    Assert-Lifecycle ($process.ExitCode -in $Expected) "$Step exit $($process.ExitCode)"
    foreach ($pattern in $Patterns) {
        Assert-Lifecycle (Select-String -LiteralPath $log -Pattern $pattern -SimpleMatch -Quiet) "$Step log evidence $pattern"
    }
    if ($Step -eq 'busy-repair' -and $process.ExitCode -eq 1603) {
        Assert-Lifecycle (Select-String -LiteralPath $log -Pattern '(?i)^(?=.*kirizen-settings\.exe)(?=.*(?:\bin use\b|sharing violation|locked by))' -Quiet) 'busy repair inconclusive without explicit Settings lock'
    }
    Assert-NoStartup
}

function New-InterruptedCopy {
    # Run the installation script inside its rollback window, then fail before
    # InstallFinalize. Type 19 displays an error. It executes no custom code.
    $path = "$work\fault-only.msi"
    [IO.File]::Copy($new.Path, $path)
    Assert-Lifecycle ((Get-Digest $path) -eq $new.Digest) 'fault copy input'
    $table = @(
        'Action^Type^Source^Target^ExtendedType'
        's72^i2^S72^L0^I4'
        'CustomAction^Action'
        'KirizenInterrupt^19^^KIRIZEN_TEST_INTERRUPT^'
    )
    [IO.File]::WriteAllLines("$work\CustomAction.idt", ($table -replace '\^', "`t"), [Text.Encoding]::ASCII)
    $db = $installer.OpenDatabase($path, 1)
    try {
        $db.Import($work, 'CustomAction.idt')
        foreach ($row in "'InstallExecute', 6500","'KirizenInterrupt', 6550") {
            $view = $db.OpenView("INSERT INTO ``InstallExecuteSequence`` (``Action``, ``Sequence``) VALUES ($row)")
            try { $view.Execute() } finally {
                $view.Close()
                [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($view)
            }
        }
        $summary = $db.SummaryInformation(1)
        try {
            $summary.Property(9) = [guid]::NewGuid().ToString('B').ToUpperInvariant()
            $summary.Persist()
        } finally {
            [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($summary)
        }
        $db.Commit()
    } finally {
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($db)
    }
    [pscustomobject]@{Path=$path; Digest=(Get-Digest $path)}
}

function New-Fixtures {
    $history = "$data\Kirizen-History-v1"
    [void](New-Item -ItemType Directory -Path $data)
    [void](New-Item -ItemType Directory -Path $history)
    $token = [guid]::NewGuid().ToString('N')
    $stamp = [DateTimeOffset]::UtcNow
    $ns = $stamp.ToUnixTimeMilliseconds() * 1000000L
    $name = 'kz-{0}-{1:yyyyMMdd-HHmmss}-{2:D20}-00001x00001.png' -f $token,$stamp,$ns
    $png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='
    [IO.File]::WriteAllBytes("$history\$name", [Convert]::FromBase64String($png))
    [IO.File]::WriteAllText("$history\kirizen-v1.lock", $token)
    $settings = "version=1`nlanguage=english`ntheme=dark`naccent=14796c`naction=ask`nmodifiers=3`nkey=119`n" +
        "resident=false`ntray=false`nhints=true`nnotifications=false`nanimations=false`nsound=false`ndirectory=`nhistory=false`n"
    [IO.File]::WriteAllText("$data\settings.ini", $settings)
    [IO.File]::WriteAllText("$data\recorder.ini", $token)
    foreach ($path in "$data\settings.ini","$data\recorder.ini","$history\kirizen-v1.lock","$history\$name") {
        $fixtures[$path] = Get-Digest $path
    }
}

function Test-SettingsWindow([string]$Step, [string]$Directory = $install, [switch]$Busy) {
    Assert-NoStartup
    $exe = "$Directory\kirizen-settings.exe"
    if ($Directory -eq $install) {
        $launch = "$menu\Kirizen Settings.lnk"
        $language = 'Settings'
    } else {
        $launch = $exe
        $language = [string]::new([char[]](0x41D,0x430,0x441,0x442,0x440,0x43E,0x439,0x43A,0x438))
    }
    $title = "Kirizen  $([char]0xB7)  $language"
    $app = Start-Process -FilePath $launch -PassThru
    Assert-Lifecycle ($app.MainModule.FileName -eq $exe) 'Settings launch identity'
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 100
            $app.Refresh()
        } until ($app.HasExited -or $app.MainWindowTitle -ceq $title -or $timer.ElapsedMilliseconds -gt 15000)
        Assert-Lifecycle (!$app.HasExited -and $app.MainWindowTitle -ceq $title -and $app.Responding) "$Step localized window"
        if ($Busy) {
            Invoke-Transaction 'busy-repair' $new '/faums' -Expected 0,1603
            $app.Refresh()
            Assert-Lifecycle (!$app.HasExited -and $app.MainWindowTitle -ceq $title -and $app.Responding) 'Settings survived busy repair'
        }
    } finally {
        if (!$app.HasExited) {
            Assert-Lifecycle ($app.CloseMainWindow() -and $app.WaitForExit(10000)) 'Settings clean close'
        }
    }
    Assert-Lifecycle ($app.ExitCode -eq 0) "$Step clean exit"
    Assert-NoStartup
    Write-Result $Step 'expected executable and localized responsive window, clean exit'
}

function Test-Relocation {
    $first = "$work\Portable A"
    $second = "$work\Portable B"
    [void](New-Item -ItemType Directory -Path $first)
    foreach ($file in $payload) { [IO.File]::Copy("$install\$file", "$first\$file") }
    [IO.File]::WriteAllText("$first\kirizen.portable", '')
    [IO.File]::WriteAllText("$first\settings.ini", "version=0`nlanguage=russian`ntheme=light`naccent=14796c`n")
    $portableDigest = Get-Digest "$first\settings.ini"
    Assert-Files $first $new
    Test-SettingsWindow 'portable-before' $first
    $source = (Resolve-Path -LiteralPath $first).ProviderPath
    Assert-Lifecycle ($source -eq "$work\Portable A" -and !(Test-Path -LiteralPath $second)) 'private relocation'
    [IO.Directory]::Move($source, $second)
    Assert-Lifecycle (!(Test-Path -LiteralPath $first) -and
        (Test-StartupConflict 'Kirizen' "`"$first\kirizen-listener.exe`"") -and
        (Test-StartupConflict 'alias' "`"$first\kirizen-listener.exe`"")) 'stale startup guard fixture'
    Assert-Files $second $new
    Test-SettingsWindow 'portable-after' $second
    Assert-Lifecycle ((Get-Digest "$second\settings.ini") -eq $portableDigest) 'relocated portable settings'
}

Assert-Guest
Assert-NoStartup
$old = Read-Package '0.1.0' $BaselineManifestSha256 '{87914C58-49CB-4101-9DDB-A48F00010000}'
$new = Read-Package '0.1.1' $CandidateManifestSha256 '{87914C58-49CB-4101-9DDB-A48F00010001}'
$installer = New-Object -ComObject WindowsInstaller.Installer
$shell = New-Object -ComObject WScript.Shell
$fixtures = @{}
Assert-State $null
[void](New-Item -ItemType Directory -Path $work)
$build = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Write-Result 'preflight' "Windows $($build.CurrentBuildNumber).$($build.UBR), standard user, $BaselineManifestSha256 $CandidateManifestSha256"
$fault = New-InterruptedCopy
$rollback = @('Executing op: FileCopy(', 'KIRIZEN_TEST_INTERRUPT', 'Rollback:')
Invoke-Transaction 'interrupted-install' $fault -Expected 1603 -Patterns $rollback
Assert-State $null
Assert-Lifecycle (!(Test-Path -LiteralPath $data)) 'rollback kept profile clean'
Write-Result 'interrupted-install' 'no product, payload, links or markers'

Invoke-Transaction 'clean-install' $new
Assert-State $new
Assert-Lifecycle (!(Test-Path -LiteralPath $data)) 'installation kept profile clean'
New-Fixtures
Test-SettingsWindow 'clean-settings'
Test-Relocation
Assert-State $new
Invoke-Transaction 'clean-remove' $new '/x'
Assert-State $null
Write-Result 'clean-remove' 'default shortcuts removed, user files intact'

Invoke-Transaction 'baseline-desktop' $old -Option 'KIRIZEN_DESKTOP=1'
Assert-State $old $true
Test-SettingsWindow 'baseline-settings'
Invoke-Transaction 'interrupted-upgrade' $fault -Expected 1603 -Patterns ($rollback + 'RemoveExistingProducts')
Assert-State $old $true
Test-SettingsWindow 'restored-settings'
Invoke-Transaction 'upgrade' $new
Assert-State $new $true
Test-SettingsWindow 'upgraded-settings'
Invoke-Transaction 'downgrade' $old -Expected 1603 -Patterns 'This or a newer version of Kirizen is already installed.'
Assert-State $new $true
Write-Result 'downgrade' 'blocked, upgraded files and desktop selection intact'

# Quarantine only known, just-verified files, never delete an existing profile.
Move-Item -LiteralPath "$install\kirizen-recorder.exe" -Destination "$work\missing-recorder.exe"
Move-Item -LiteralPath "$menu\Kirizen Recorder.lnk" -Destination "$work\missing-recorder.lnk"
Invoke-Transaction 'repair' $new '/faums'
Assert-State $new $true
Test-SettingsWindow 'repaired-settings'
Invoke-Transaction 'remove-upgrade' $new '/x'
Assert-State $null
Write-Result 'remove-upgrade' 'product, payload, markers and shortcuts removed, user files intact'

# Run last. A reboot request is a separate unresolved outcome. Never reboot,
# kill an application or try to clean up an uncertain transaction.
Invoke-Transaction 'candidate-desktop' $new -Option 'KIRIZEN_DESKTOP=1'
Assert-State $new $true
Test-SettingsWindow 'busy-settings' -Busy
Assert-State $new $true
Invoke-Transaction 'remove-busy' $new '/x'
Assert-State $null
Write-Result 'complete' 'all lifecycle assertions passed'
