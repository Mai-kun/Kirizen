# Build an unsigned, per-user x64 MSI from a trusted local release stage.
# Run this packaging step under BuildMgr. No application or installer is launched.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Source,
    [Parameter(Mandatory)][string]$Output,
    [ValidatePattern('^(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,4})$')]
    [string]$Version = '0.1.2'
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$stage = (Get-Item -LiteralPath $Source).FullName
$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
if ([IO.Path]::GetExtension($destination) -ne '.msi' -or (Test-Path -LiteralPath $destination)) {
    throw 'Specify a new .msi file in an existing output directory.'
}
$parts = [version]$Version
if ($parts.Major -gt 255 -or $parts.Minor -gt 255 -or $parts.Build -gt 65535) {
    throw 'Version exceeds the Windows Installer limits of 255.255.65535.'
}
# The product changes for each distinct MSI version. Component and family IDs stay fixed.
$suffix = '{0:X2}{1:X2}{2:X4}' -f $parts.Major, $parts.Minor, $parts.Build
$product = "{87914C58-49CB-4101-9DDB-A48F$suffix}"
$family = '{8A638FAA-BA72-490B-BD21-2ED9095FA0C8}'
$package = [guid]::NewGuid().ToString('B').ToUpperInvariant()
$work = Join-Path (Split-Path -Parent $destination) "kirizen-msi-$package"

# IDT is the Windows Installer table interchange format. Use ^ for tabs in source
# so editors preserve empty columns. All MSI identifiers and labels are ASCII.
function Import-MsiTable([string]$Name, [string]$Text) {
    $idt = ($Text.TrimEnd("`r", "`n") -replace '\r?\n', "`r`n").Replace('^', "`t")
    [IO.File]::WriteAllText("$work\$Name.idt", "$idt`r`n", [Text.Encoding]::ASCII)
    $db.Import($work, "$Name.idt")
}

function Release-MsiObject($Object) {
    if ($null -ne $Object) {
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($Object)
    }
}

$installer = $db = $summary = $view = $stream = $null
[void](New-Item -ItemType Directory -Path $work)
try {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $db = $installer.OpenDatabase("$work\package.msi", 3) # msiOpenDatabaseModeCreate
    $payload = [ordered]@{
        Capture  = 'kirizen.exe'
        Settings = 'KIRIZENS.EXE|kirizen-settings.exe'
        Listener = 'KIRIZENL.EXE|kirizen-listener.exe'
        Recorder = 'KIRIZENR.EXE|kirizen-recorder.exe'
        License  = 'LICENSE'
        Notices  = 'NOTICES.TXT|THIRD_PARTY_NOTICES.txt'
        Usage    = 'USAGE.md'
    }
    $files = @(
        'File^Component_^FileName^FileSize^Version^Language^Attributes^Sequence'
        's72^s72^l255^i4^S72^S20^I2^i2'
        'File^File'
    )
    $hashes = @(
        'File_^Options^HashPart1^HashPart2^HashPart3^HashPart4'
        's72^i2^i4^i4^i4^i4'
        'MsiFileHash^File_'
    )
    $sequence = 0
    foreach ($id in $payload.Keys) {
        $name = $payload[$id].Split('|')[-1]
        $sourceFile = Get-Item -LiteralPath (Join-Path $stage $name)
        if ($sourceFile.PSIsContainer -or ($sourceFile.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $sourceFile.Length -le 0 -or $sourceFile.Length -gt [int]::MaxValue) {
            throw "Invalid package input $name"
        }
        # Cabinet members are File table primary keys, in File.Sequence order.
        [IO.File]::Copy($sourceFile.FullName, "$work\$id")
        $sequence++
        $files += "$id^Application^$($payload[$id])^$($sourceFile.Length)^^^16896^$sequence"
        $hash = $installer.FileHash("$work\$id", 0)
        try {
            $fields = foreach ($index in 1..4) { $hash.IntegerData($index) }
            $hashes += "$id^0^$($fields -join '^')"
        } finally {
            Release-MsiObject $hash
        }
    }
    $directives = @(
        '.Set CabinetNameTemplate=kirizen.cab'
        '.Set DiskDirectoryTemplate=.'
        '.Set MaxDiskSize=0'
        '.Set Cabinet=on'
        '.Set Compress=on'
        '.Set CompressionType=MSZIP'
    ) + @($payload.Keys)
    [IO.File]::WriteAllLines("$work\payload.ddf", [string[]]$directives, [Text.Encoding]::ASCII)
    Push-Location -LiteralPath $work
    try {
        & "$env:SystemRoot\System32\makecab.exe" /F payload.ddf
        if ($LASTEXITCODE -ne 0) { throw "makecab failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
    $stream = $installer.CreateRecord(2)
    $stream.StringData(1) = 'kirizen.cab'
    $stream.SetStream(2, "$work\kirizen.cab")
    $view = $db.OpenView('INSERT INTO `_Streams` (`Name`, `Data`) VALUES (?, ?)')
    $view.Execute($stream)
    $view.Close()

    Import-MsiTable Property @"
Property^Value
s72^l0
Property^Property
ProductName^Kirizen
Manufacturer^Mai-kun
ProductVersion^$Version
ProductLanguage^1033
ProductCode^$product
UpgradeCode^$family
SecureCustomProperties^KIRIZEN_DESKTOP;OLDERPRODUCTS;NEWERPRODUCTS
MSIRESTARTMANAGERCONTROL^DisableShutdown
MSIDISABLERMRESTART^1
REBOOT^ReallySuppress
ARPNOMODIFY^1
"@
    Import-MsiTable Directory @'
Directory^Directory_Parent^DefaultDir
s72^S72^l255
Directory^Directory
TARGETDIR^^SourceDir
LocalAppDataFolder^TARGETDIR^.
ProgramsDir^LocalAppDataFolder^Programs
KirizenDir^ProgramsDir^Kirizen
ProgramMenuFolder^TARGETDIR^.
DesktopFolder^TARGETDIR^.
'@
    # 256 = 64-bit, 4 = HKCU registry key path. No Run entry belongs to MSI.
    Import-MsiTable Component @'
Component^ComponentId^Directory_^Attributes^Condition^KeyPath
s72^S38^s72^i2^S255^S72
Component^Component
Application^{2FF36976-9F11-4415-A903-DA63DD3853B3}^KirizenDir^260^^ApplicationMarker
DesktopLink^{96688CA4-8656-4833-B393-D8532D8DF9D4}^DesktopFolder^260^^DesktopMarker
'@
    Import-MsiTable Registry @'
Registry^Root^Key^Name^Value^Component_
s72^i2^l255^L255^L0^s72
Registry^Registry
ApplicationMarker^1^Software\Kirizen\Installer^Installed^[ProductVersion]^Application
DesktopMarker^1^Software\Kirizen\Installer^Desktop^#1^DesktopLink
'@
    Import-MsiTable Feature @'
Feature^Feature_Parent^Title^Description^Display^Level^Directory_^Attributes
s38^S38^L64^L255^I2^i2^S72^i2
Feature^Feature
Core^^Kirizen^^1^1^KirizenDir^24
Desktop^Core^Desktop shortcut^^2^200^^8
'@
    Import-MsiTable FeatureComponents @'
Feature_^Component_
s38^s72
FeatureComponents^Feature_^Component_
Core^Application
Desktop^DesktopLink
'@
    Import-MsiTable Condition @'
Feature_^Level^Condition
s38^i2^S255
Condition^Feature_^Level
Desktop^1^KIRIZEN_DESKTOP = "1"
'@
    Import-MsiTable File ($files -join "`r`n")
    Import-MsiTable MsiFileHash ($hashes -join "`r`n")
    Import-MsiTable Media @"
DiskId^LastSequence^DiskPrompt^Cabinet^VolumeLabel^Source
i2^i2^L64^S255^S32^S72
Media^DiskId
1^$sequence^^#kirizen.cab^^
"@
    Import-MsiTable Shortcut @'
Shortcut^Directory_^Name^Component_^Target^Arguments^Description^Hotkey^Icon_^IconIndex^ShowCmd^WkDir^DisplayResourceDLL^DisplayResourceId^DescriptionResourceDLL^DescriptionResourceId
s72^s72^l128^s72^s72^S255^L255^I2^S72^I2^I2^S72^S255^I2^S255^I2
Shortcut^Shortcut
CaptureMenu^ProgramMenuFolder^KIRIZEN|Kirizen Capture^Application^[#Capture]^^^^^^1^KirizenDir^^^^
SettingsMenu^ProgramMenuFolder^KIRIZENS|Kirizen Settings^Application^[#Settings]^^^^^^1^KirizenDir^^^^
RecorderMenu^ProgramMenuFolder^KIRIZENR|Kirizen Recorder^Application^[#Recorder]^^^^^^1^KirizenDir^^^^
CaptureDesktop^DesktopFolder^KIRIZEN|Kirizen Capture^DesktopLink^[#Capture]^^^^^^1^KirizenDir^^^^
'@
    Import-MsiTable RemoveFile @'
FileKey^Component_^FileName^DirProperty^InstallMode
s72^s72^L255^s72^i2
RemoveFile^FileKey
EmptyInstallFolder^Application^^KirizenDir^2
'@
    # Only migrate older installations. Block another product of this version
    # or newer before starting a transaction. Remove within the rollback window.
    Import-MsiTable Upgrade @"
UpgradeCode^VersionMin^VersionMax^Language^Attributes^Remove^ActionProperty
s38^S20^S20^S255^i4^S255^s72
Upgrade^UpgradeCode^VersionMin^VersionMax^Language^Attributes
$family^^$Version^^1^^OLDERPRODUCTS
$family^$Version^^^258^^NEWERPRODUCTS
"@
    Import-MsiTable RegLocator @'
Signature_^Root^Key^Name^Type
s72^i2^s255^S255^I2
RegLocator^Signature_
CurrentBuild^2^SOFTWARE\Microsoft\Windows NT\CurrentVersion^CurrentBuildNumber^18
'@
    Import-MsiTable AppSearch @'
Property^Signature_
s72^s72
AppSearch^Property^Signature_
WINDOWSBUILD^CurrentBuild
'@
    Import-MsiTable LaunchCondition @'
Condition^Description
s255^l255
LaunchCondition^Condition
NOT ALLUSERS^Install Kirizen for the current user only.
Installed OR (Msix64 AND MsiNTProductType = 1 AND WINDOWSBUILD >= 22000)^Kirizen requires Windows 11 x64.
Installed OR NOT NEWERPRODUCTS^This or a newer version of Kirizen is already installed.
'@
    Import-MsiTable InstallExecuteSequence @'
Action^Condition^Sequence
s72^S255^I2
InstallExecuteSequence^Action
FindRelatedProducts^^25
AppSearch^^50
LaunchConditions^^100
ValidateProductID^^700
CostInitialize^^800
FileCost^^900
CostFinalize^^1000
MigrateFeatureStates^^1200
InstallValidate^^1400
InstallInitialize^^1500
RemoveExistingProducts^OLDERPRODUCTS^1501
ProcessComponents^^1600
UnpublishFeatures^^1800
RemoveRegistryValues^^2600
RemoveShortcuts^^3200
RemoveFiles^^3500
InstallFiles^^4000
CreateShortcuts^^4500
WriteRegistryValues^^5000
RegisterUser^^6000
RegisterProduct^^6100
PublishFeatures^^6300
PublishProduct^^6400
InstallFinalize^^6600
'@
    $summary = $db.SummaryInformation(10)
    $summary.Property(1) = 1252
    $summary.Property(2) = 'Installation Database'
    $summary.Property(3) = 'Kirizen'
    $summary.Property(4) = 'Mai-kun'
    $summary.Property(7) = 'x64;1033'
    $summary.Property(9) = $package
    $summary.Property(14) = 500
    $summary.Property(15) = 10 # compressed, long names, no elevated privileges
    $summary.Property(18) = 'Kirizen MSI packager'
    $summary.Persist()
    $db.Commit()
    Release-MsiObject $view
    $view = $null
    Release-MsiObject $stream
    $stream = $null
    Release-MsiObject $summary
    $summary = $null
    Release-MsiObject $db
    $db = $null
    [IO.File]::Move("$work\package.msi", $destination)
} finally {
    Release-MsiObject $view
    Release-MsiObject $stream
    Release-MsiObject $summary
    Release-MsiObject $db
    Release-MsiObject $installer
    if ((Resolve-Path -LiteralPath $work).ProviderPath -eq $work) {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}
