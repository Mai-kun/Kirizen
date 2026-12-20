# Inspect a locally built MSI without installing it. Expand only this package's
# expected cabinet members in a disposable directory and compare their bytes.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Path,
    [Parameter(Mandatory)][string]$Source,
    [string]$Version = '0.1.2'
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$msi = (Get-Item -LiteralPath $Path).FullName
$stage = (Get-Item -LiteralPath $Source).FullName
$work = Join-Path ([IO.Path]::GetTempPath()) "kirizen-inspect-$([guid]::NewGuid())"
$installer = $db = $summary = $view = $record = $null

function Assert-Msi($Condition, [string]$Message) {
    if (!$Condition) { throw "MSI inspection failed for $Message" }
}

# Each requested table has a unique first column, except Upgrade where the
# action property is selected first. Retain nulls as empty strings.
function Read-MsiRows([string]$Table, [string[]]$Columns) {
    $select = ($Columns | ForEach-Object { '`' + $_ + '`' }) -join ', '
    $rows = @{}
    $query = $db.OpenView("SELECT $select FROM ``$Table``")
    try {
        [void]$query.Execute()
        while ($null -ne ($row = $query.Fetch())) {
            try {
                $key = $row.StringData(1)
                $values = for ($column = 2; $column -le $Columns.Length; $column++) {
                    [string]$row.StringData($column)
                }
                $rows.Add($key, ($values -join '|'))
            } finally {
                [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($row)
            }
        }
        [void]$query.Close()
        return $rows
    } finally {
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($query)
    }
}

function Get-PayloadDigest([string]$File) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $stream = [IO.File]::OpenRead($File)
        try {
            return [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '')
        } finally {
            $stream.Dispose()
        }
    } finally {
        $sha.Dispose()
    }
}

function Assert-X64([string]$File) {
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($File))
    try {
        Assert-Msi ($reader.ReadUInt16() -eq 0x5A4D) 'DOS header'
        $reader.BaseStream.Position = 0x3C
        $reader.BaseStream.Position = $reader.ReadUInt32()
        Assert-Msi ($reader.ReadUInt32() -eq 0x4550 -and $reader.ReadUInt16() -eq 0x8664) 'AMD64 PE'
    } finally {
        $reader.Dispose()
    }
}

[void](New-Item -ItemType Directory -Path $work)
try {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $db = $installer.OpenDatabase($msi, 0) # msiOpenDatabaseModeReadOnly
    $summary = $db.SummaryInformation(0)
    Assert-Msi ($summary.Property(7) -ceq 'x64;1033' -and $summary.Property(15) -eq 10) 'package flags'
    $properties = Read-MsiRows Property Property,Value
    Assert-Msi ($properties.ProductName -ceq 'Kirizen' -and $properties.ProductVersion -ceq $Version) 'identity'
    Assert-Msi (!$properties.ContainsKey('ALLUSERS') -and !$properties.ContainsKey('KIRIZEN_DESKTOP')) 'user defaults'
    Assert-Msi ($properties.MSIRESTARTMANAGERCONTROL -ceq 'DisableShutdown') 'shutdown policy'
    $parts = [version]$Version
    $suffix = '{0:X2}{1:X2}{2:X4}' -f $parts.Major, $parts.Minor, $parts.Build
    Assert-Msi ($properties.ProductCode -ceq "{87914C58-49CB-4101-9DDB-A48F$suffix}") 'product code'
    $guards = Read-MsiRows LaunchCondition Condition,Description
    Assert-Msi ($guards.Count -eq 3 -and $guards.ContainsKey('NOT ALLUSERS') -and
        $guards.ContainsKey('Installed OR (Msix64 AND MsiNTProductType = 1 AND WINDOWSBUILD >= 22000)') -and
        $guards.ContainsKey('Installed OR NOT NEWERPRODUCTS')) 'install guards'
    $search = Read-MsiRows AppSearch Property,Signature_
    $locator = Read-MsiRows RegLocator Signature_,Root,Key,Name,Type
    Assert-Msi ($search.WINDOWSBUILD -ceq 'CurrentBuild' -and
        $locator.CurrentBuild -ceq '2|SOFTWARE\Microsoft\Windows NT\CurrentVersion|CurrentBuildNumber|18') 'build lookup'
    $bindings = Read-MsiRows FeatureComponents Feature_,Component_
    $components = Read-MsiRows Component Component,Directory_,Attributes,KeyPath
    Assert-Msi ($bindings.Count -eq 2 -and $bindings.Core -ceq 'Application' -and
        $bindings.Desktop -ceq 'DesktopLink' -and $components.Count -eq 2 -and
        $components.Application -ceq 'KirizenDir|260|ApplicationMarker' -and
        $components.DesktopLink -ceq 'DesktopFolder|260|DesktopMarker') 'component key paths'
    $actions = Read-MsiRows InstallExecuteSequence Action,Condition,Sequence
    Assert-Msi ($actions.RemoveExistingProducts -ceq 'OLDERPRODUCTS|1501' -and
        $actions.MigrateFeatureStates -ceq '|1200' -and $actions.AppSearch -ceq '|50') 'upgrade guards'
    $tables = Read-MsiRows _Tables Name
    Assert-Msi (!$tables.ContainsKey('CustomAction') -and !$tables.ContainsKey('ServiceInstall')) 'standard actions'
    $sequence = Read-MsiRows InstallExecuteSequence Action,Sequence
    Assert-Msi ([int]$sequence.FindRelatedProducts -lt [int]$sequence.LaunchConditions -and
        [int]$sequence.InstallInitialize -lt [int]$sequence.RemoveExistingProducts -and
        [int]$sequence.RemoveExistingProducts -lt [int]$sequence.ProcessComponents) 'upgrade sequence'
    $family = '{8A638FAA-BA72-490B-BD21-2ED9095FA0C8}'
    $upgrades = Read-MsiRows Upgrade ActionProperty,UpgradeCode,VersionMin,VersionMax,Attributes
    Assert-Msi ($properties.UpgradeCode -ceq $family -and $upgrades.Count -eq 2 -and
        $upgrades.OLDERPRODUCTS -ceq "$family||$Version|1" -and
        $upgrades.NEWERPRODUCTS -ceq "$family|$Version||258") 'version ranges'
    $folders = Read-MsiRows Directory Directory,Directory_Parent,DefaultDir
    Assert-Msi ($folders.ProgramsDir -ceq 'LocalAppDataFolder|Programs' -and
        $folders.KirizenDir -ceq 'ProgramsDir|Kirizen') 'install location'
    $registry = Read-MsiRows Registry Registry,Root,Key,Name
    Assert-Msi ($registry.Count -eq 2 -and
        $registry.ApplicationMarker -ceq '1|Software\Kirizen\Installer|Installed' -and
        $registry.DesktopMarker -ceq '1|Software\Kirizen\Installer|Desktop') 'HKCU markers'
    $removal = Read-MsiRows RemoveFile FileKey,FileName,DirProperty,InstallMode
    Assert-Msi ($removal.Count -eq 1 -and $removal.EmptyInstallFolder -ceq '|KirizenDir|2') 'empty folder removal'
    $features = Read-MsiRows Feature Feature,Level
    $optIn = Read-MsiRows Condition Feature_,Level,Condition
    Assert-Msi ($features.Core -eq '1' -and $features.Desktop -eq '200' -and
        $optIn.Desktop -ceq '1|KIRIZEN_DESKTOP = "1"') 'desktop opt-in'
    $links = Read-MsiRows Shortcut Shortcut,Directory_,Component_,Target,Arguments
    Assert-Msi ($links.Count -eq 4 -and $links.CaptureDesktop -ceq 'DesktopFolder|DesktopLink|[#Capture]|') 'desktop shortcut'
    foreach ($id in 'Capture','Settings','Recorder') {
        Assert-Msi ($links["${id}Menu"] -ceq "ProgramMenuFolder|Application|[#$id]|") "$id menu shortcut"
    }

    $expected = [ordered]@{
        Capture = 'kirizen.exe'
        Settings = 'KIRIZENS.EXE|kirizen-settings.exe'
        Listener = 'KIRIZENL.EXE|kirizen-listener.exe'
        Recorder = 'KIRIZENR.EXE|kirizen-recorder.exe'
        License = 'LICENSE'
        Notices = 'NOTICES.TXT|THIRD_PARTY_NOTICES.txt'
        Usage = 'USAGE.md'
    }
    $files = Read-MsiRows File File,FileName,FileSize,Sequence,Component_
    $hashes = Read-MsiRows MsiFileHash File_,HashPart1,HashPart2,HashPart3,HashPart4
    $media = Read-MsiRows Media DiskId,LastSequence,Cabinet
    Assert-Msi ($files.Count -eq 7 -and $hashes.Count -eq 7 -and $media.Count -eq 1 -and
        $media['1'] -ceq '7|#kirizen.cab') 'embedded media'
    $view = $db.OpenView('SELECT `Data` FROM `_Streams` WHERE `Name` = ''kirizen.cab''')
    $view.Execute()
    $record = $view.Fetch()
    $length = $record.DataSize(1)
    Assert-Msi ($length -gt 0 -and $length -le 256MB) 'cabinet size'
    # msiReadStreamBytes returns one character per byte, including NUL.
    $bytes = [Text.Encoding]::GetEncoding(28591).GetBytes($record.ReadStream(1, $length, 1))
    Assert-Msi ($bytes.Length -eq $length) 'cabinet read'
    [IO.File]::WriteAllBytes("$work\kirizen.cab", $bytes)
    $view.Close()
    Push-Location -LiteralPath $work
    try {
        & "$env:SystemRoot\System32\expand.exe" kirizen.cab '-F:*' . | Out-Null
        Assert-Msi ($LASTEXITCODE -eq 0) 'expand.exe'
    } finally {
        Pop-Location
    }
    Assert-Msi (@(Get-ChildItem -LiteralPath $work -Force).Count -eq 8) 'cabinet member count'
    $index = 0
    foreach ($id in $expected.Keys) {
        $index++
        $name = $expected[$id].Split('|')[-1]
        $original = Get-Item -LiteralPath (Join-Path $stage $name)
        $member = Join-Path $work $id
        Assert-Msi ($files[$id] -ceq "$($expected[$id])|$($original.Length)|$index|Application") "$name metadata"
        $hash = $installer.FileHash($original.FullName, 0)
        try {
            $fields = foreach ($part in 1..4) { $hash.IntegerData($part) }
            Assert-Msi ($hashes[$id] -ceq ($fields -join '|')) "$name repair hash"
        } finally {
            [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($hash)
        }
        if ($name.EndsWith('.exe')) { Assert-X64 $member }
        $digest = Get-PayloadDigest $member
        Assert-Msi ($digest -ceq (Get-PayloadDigest $original.FullName)) "$name bytes"
        "$name SHA256 $digest"
    }
    "Verified Kirizen $Version $($properties.ProductCode), x64, seven payload files and four shortcut definitions."
} finally {
    foreach ($object in $record, $view, $summary, $db, $installer) {
        if ($null -ne $object) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($object) }
    }
    if ((Resolve-Path -LiteralPath $work).ProviderPath -eq $work) {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}
