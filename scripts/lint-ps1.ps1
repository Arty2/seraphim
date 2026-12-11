<#
.SYNOPSIS
    Parses every PowerShell script in the repository and fails on a syntax error.

.DESCRIPTION
    Only parses; nothing runs. CI runs it in both Windows PowerShell 5.1 (powershell)
    and PowerShell 7 (pwsh), since testers may use either and 5.1 refuses newer syntax
    (?? ?: ?. and the like). Exit code 1 lists each error with its file and line.

.EXAMPLE
    pwsh -NoProfile -File scripts/lint-ps1.ps1
#>
$root = Split-Path -Parent $PSScriptRoot
$files = @(Get-ChildItem -Path $root -Recurse -File -Include '*.ps1', '*.psm1', '*.psd1' |
    Where-Object { $_.FullName -notmatch '[\\/](target|\.git)[\\/]' })
$failed = 0
foreach ($f in $files) {
    $tokens = $null
    $errors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($f.FullName, [ref]$tokens, [ref]$errors)
    $rel = $f.FullName.Substring($root.Length + 1)
    if ($errors -and $errors.Count -gt 0) {
        $failed++
        foreach ($e in $errors) {
            Write-Host ("{0}:{1}:{2}: {3}" -f $rel, $e.Extent.StartLineNumber, $e.Extent.StartColumnNumber, $e.Message)
        }
    } else {
        Write-Host "ok    $rel"
    }
}
Write-Host ("PowerShell {0}: {1} files, {2} with errors" -f $PSVersionTable.PSVersion, $files.Count, $failed)
if ($failed -gt 0) { exit 1 }
exit 0
