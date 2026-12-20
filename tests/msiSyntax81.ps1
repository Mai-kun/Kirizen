# Syntax only. No script evaluation or Windows Installer activity.
$ErrorActionPreference = 'Stop'
Write-Output "PowerShell $($PSVersionTable.PSVersion)"
foreach ($file in Get-ChildItem -LiteralPath "$PSScriptRoot\..\packaging" -Filter '*.ps1' -File) {
    $tokens = $errorsFound = $null
    $null = [System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$errorsFound)
    if ($errorsFound.Count) { throw $errorsFound[0].Message }
    Write-Output "Parsed $($file.Name)"
}
