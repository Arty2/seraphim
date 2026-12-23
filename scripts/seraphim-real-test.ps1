<#
.SYNOPSIS
    Seraphim's automated test on this PC's real monitors, putting every screen it touches
    back as it was: the same checks as seraphim-demo-test.ps1, with -Mode Real.

.DESCRIPTION
    Uses the real Seraphim (starting it if it isn't running), on secondary and
    audience displays, never the main one while another is connected (with a single
    display, that one), without asking. Every screen it touched is put
    back at the end, even after a failure or Ctrl+C. Display settings are never changed.
    The report, logs and the zip to send for review are as in seraphim-demo-test.ps1.

.PARAMETER Bin
    The folder with seraphim.exe and seraphim-cli.exe (as in seraphim-demo-test.ps1).

.PARAMETER Out
    Where the report goes. Default: seraphim-test-real-<date-time> in this script's
    folder.

.PARAMETER Yes
    Kept for older command lines; the run never asks.

.PARAMETER NoPause
    Don't wait for Enter at the end when a check failed.

.EXAMPLE
    .\seraphim-real-test.ps1
#>
[CmdletBinding()]
param(
    [string]$Bin,
    [string]$Out,
    [switch]$Yes,
    [switch]$NoPause
)

$forward = @{ Mode = 'Real' }
if ($Bin) { $forward.Bin = $Bin }
if ($Out) { $forward.Out = $Out }
if ($Yes) { $forward.Yes = $true }
if ($NoPause) { $forward.NoPause = $true }
& (Join-Path $PSScriptRoot 'seraphim-demo-test.ps1') @forward
# The run never fails as a whole; results.md says what did.
exit 0
