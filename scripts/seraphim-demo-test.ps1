<#
.SYNOPSIS
    Seraphim's automated test on Windows: drives the app through seraphim-cli, checks
    its answers, saves screenshots of what needs a look, and writes a report.

.DESCRIPTION
    Two modes:

    -Mode Demo (default)
        Starts `seraphim.exe --demo` (made-up monitors; nothing on the real screens
        changes), runs every check against it, saves the app's own view screenshots
        (`--screenshots`), and closes it.

    -Mode Real
        Uses the real Seraphim on this PC's monitors (starting it if it isn't running).
        It picks secondary and audience displays, never the main one (the one being worked
        on) while another is connected: the least in use first, then an audience display
        first. With a single display, it uses that one. Without asking, it
        shows patterns, blackouts and a countdown on them for a few seconds each, and puts
        every screen it touched back as it was at the end, even when a check fails or the
        run is stopped with Ctrl+C. Display settings are never changed (the CLI can't).

    Everything goes in one folder (-Out; by default seraphim-test-<mode>-<date-time> in
    this script's folder) and, at the end, one zip of it in this script's folder; the folder
    is deleted (unless given with -Out) once the zip is made and opens. In it:
      results.md      the report: every check, passed or failed, and what to look at
      cli-log.txt     every seraphim-cli call and its answer
      state-*.json    what every screen showed before and after
      screen-*.png    the screens as Seraphim drew them
      app-*.png       Seraphim's own window; views\ its views (demo)
      app-logs\       Seraphim's own log files from this run
    The zip is named seraphim_v<version>_<demo|real>_<YYYY-MM-DD>_<HH-MM>.zip (the
    version tested, the mode and when the run started). With a failed check, the window
    waits for Enter at the end, so the screens and the report can be looked at first
    (-NoPause: it doesn't). For review, send the zip, with notes on the checks by eye listed in results.md (how
    a fade looks, sound, video, a projector: things only a person can judge).

    Nothing fails the run as a whole: a failed check, a missing seraphim.exe or an app
    that doesn't answer is a failed line in the report, the checks that can still run
    do, and the report, logs and zip are always made. Exit code: always 0; results.md
    says what failed.

.PARAMETER Mode
    Demo or Real.

.PARAMETER Bin
    The folder with seraphim.exe and seraphim-cli.exe. Default: the folder this script's
    is in (the download) if they're there, or this script's own, else ..\target\release, else ..\target\debug.

.PARAMETER Out
    Where the report goes. Default: seraphim-test-<mode>-<date-time> in this script's
    folder.

.PARAMETER Yes
    Kept for older command lines; the run never asks.

.PARAMETER NoPause
    Don't wait for Enter at the end when a check failed (for unattended runs).

.EXAMPLE
    .\seraphim-demo-test.ps1
    .\seraphim-demo-test.ps1 -Mode Real -Out C:\Temp\seraphim-real
    (seraphim-real-test.ps1 does the same as -Mode Real.)
#>
[CmdletBinding()]
param(
    [ValidateSet('Demo', 'Real')]
    [string]$Mode = 'Demo',
    [string]$Bin,
    [string]$Out,
    [switch]$Yes,
    [switch]$NoPause
)

Set-StrictMode -Version 3
$ErrorActionPreference = 'Stop'

# How long the app may take to start answering, and between a timer's two readings.
$StartTimeoutSec = 30
$TickWaitSec = 2

# --- Where things are -------------------------------------------------------------------

function Find-Bin {
    $candidates = @(
        (Join-Path $PSScriptRoot '..'),
        $PSScriptRoot,
        (Join-Path $PSScriptRoot '..\target\release'),
        (Join-Path $PSScriptRoot '..\target\debug')
    )
    if ($Bin) { $candidates = @($Bin) }
    foreach ($c in $candidates) {
        if ((Test-Path (Join-Path $c 'seraphim.exe')) -and (Test-Path (Join-Path $c 'seraphim-cli.exe'))) {
            return (Resolve-Path $c).Path
        }
    }
    return $null
}

$BinDir = Find-Bin
$App = if ($BinDir) { Join-Path $BinDir 'seraphim.exe' } else { $null }
$Cli = if ($BinDir) { Join-Path $BinDir 'seraphim-cli.exe' } else { $null }
$OwnOut = -not $Out
if ($OwnOut) {
    $Out = Join-Path $PSScriptRoot ("seraphim-test-{0}-{1}" -f $Mode.ToLower(), (Get-Date -Format 'yyyyMMdd-HHmmss'))
}
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$Log = Join-Path $Out 'cli-log.txt'
$Demo = $Mode -eq 'Demo'
$RunStart = Get-Date
# The demo apps this run started: their logs are in their own temporary folders.
$DemoPids = New-Object System.Collections.Generic.List[int]

# --- Running the CLI --------------------------------------------------------------------

# Runs seraphim-cli with these words (plus --demo in demo mode). Returns the exit code,
# the JSON reply (or $null) and the error text.
function Invoke-Cli {
    param([string[]]$Words)
    if (-not $Cli) { return [pscustomobject]@{ Code = -1; Json = $null; Error = 'seraphim-cli.exe not found' } }
    $all = @()
    if ($Demo) { $all += '--demo' }
    $all += $Words
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Cli
    $psi.Arguments = ($all | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -join ' '
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    # seraphim-cli writes UTF-8; read as the console's code page, ... and non-ASCII names break.
    $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $psi.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $stdout = $p.StandardOutput.ReadToEnd()
    $stderr = $p.StandardError.ReadToEnd()
    $p.WaitForExit()
    $json = $null
    if ($stdout.Trim()) {
        try { $json = $stdout | ConvertFrom-Json } catch { $json = $null }
    }
    Add-Content -Path $Log -Value ("> seraphim-cli {0}`n  exit {1}`n  {2}{3}" -f $psi.Arguments, $p.ExitCode, $stdout.Trim(), $stderr.Trim()) -Encoding UTF8
    return [pscustomobject]@{ Code = $p.ExitCode; Json = $json; Error = $stderr.Trim(); Out = $stdout }
}

# Runs seraphim-cli for a command that keeps going (`watch`): its first line of output
# within $Seconds, then it's stopped. Returns the line ($null if none came).
function Invoke-CliFirstLine {
    param([string[]]$Words, [int]$Seconds)
    if (-not $Cli) { return $null }
    $all = @()
    if ($Demo) { $all += '--demo' }
    $all += $Words
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Cli
    $psi.Arguments = $all -join ' '
    $psi.RedirectStandardOutput = $true
    $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    try {
        $read = $p.StandardOutput.ReadLineAsync()
        $line = if ($read.Wait($Seconds * 1000)) { $read.Result } else { $null }
    } finally {
        if (-not $p.HasExited) { $p.Kill() }
    }
    Add-Content -Path $Log -Value ("> seraphim-cli {0}`n  first line: {1}" -f $psi.Arguments, $line) -Encoding UTF8
    return $line
}

# The app's `state`, or $null when it doesn't answer.
function Get-State {
    $r = Invoke-Cli @('state')
    if ($r.Code -ne 0 -or -not $r.Json) { return $null }
    return $r.Json.data
}

# The temporary folder(s) of the demo app with process id $Id, made by it as
# seraphim-demo-<when it started>-<id>.
function Get-DemoDir {
    param([int]$Id)
    @(Get-ChildItem -LiteralPath $env:TEMP -Directory -Filter "seraphim-demo-*-$Id" -ErrorAction SilentlyContinue |
            ForEach-Object { $_.FullName })
}

function Get-Screen {
    param($State, [int]$Number)
    return $State.screens | Where-Object { $_.number -eq $Number } | Select-Object -First 1
}

# --- Checks and the report --------------------------------------------------------------

$Results = New-Object System.Collections.Generic.List[object]
$PreviewWasOff = $false

# Runs one check: $Test returns $true (passed) or a string saying what was wrong. A
# check that throws fails with the error.
function Check {
    param([string]$Name, [scriptblock]$Test, [string]$Shot)
    $ok = $false
    $why = ''
    try {
        $r = & $Test
        if ($r -is [bool] -and $r) { $ok = $true } elseif ($r -is [string]) { $why = $r } else { $why = 'not as expected' }
    } catch {
        $why = $_.Exception.Message
    }
    $Results.Add([pscustomobject]@{ Name = $Name; Ok = $ok; Skipped = $false; Why = $why; Shot = $Shot })
    $mark = if ($ok) { 'PASS' } else { 'FAIL' }
    Write-Host ("[{0}] {1}{2}" -f $mark, $Name, $(if ($why) { " - $why" } else { '' }))
}

# A check left out on purpose (it would change what someone set up): in the report as
# skipped, with why, and not counted as failed.
function Skip {
    param([string]$Name, [string]$Why)
    $Results.Add([pscustomobject]@{ Name = $Name; Ok = $false; Skipped = $true; Why = $Why; Shot = $null })
    Write-Host ("[SKIP] {0} - {1}" -f $Name, $Why)
}

# A screen saved through the CLI, as Seraphim draws it.
# A failure is a failed check, not the end of the run: $null comes back.
function Save-ScreenShot {
    param([int]$Number, [string]$Name)
    $file = Join-Path $Out ("screen-{0}-{1}.png" -f $Number, $Name)
    if (Test-Path $file) { Remove-Item $file }
    $r = Invoke-Cli @('screenshot', "$Number", $file)
    if ($r.Code -ne 0) {
        $Results.Add([pscustomobject]@{ Name = "screenshot of screen $Number ($Name)"; Ok = $false; Skipped = $false; Why = "exit $($r.Code): $($r.Error)"; Shot = $null })
        Write-Host "[FAIL] screenshot of screen $Number ($Name) - exit $($r.Code)"
        return $null
    }
    return $file
}

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SeraphimTestWin32 {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);

    // Pixels brighter than near-black, every `step`th one across and down (all of the
    // picture, so a 1 px grid line or a clock's digits are found).
    public static long CountLit(string file, int step) {
        using (var bmp = new System.Drawing.Bitmap(file)) {
            var rect = new System.Drawing.Rectangle(0, 0, bmp.Width, bmp.Height);
            var data = bmp.LockBits(rect, System.Drawing.Imaging.ImageLockMode.ReadOnly,
                System.Drawing.Imaging.PixelFormat.Format32bppArgb);
            try {
                long lit = 0;
                var row = new byte[data.Stride];
                for (int y = 0; y < bmp.Height; y += step) {
                    Marshal.Copy(data.Scan0 + y * data.Stride, row, 0, data.Stride);
                    for (int x = 0; x < bmp.Width; x += step) {
                        int i = x * 4;
                        if (row[i] > 8 || row[i + 1] > 8 || row[i + 2] > 8) lit++;
                    }
                }
                return lit;
            } finally { bmp.UnlockBits(data); }
        }
    }

    // The color at a point given as fractions of the picture, packed 0xRRGGBB.
    public static int ColorAt(string file, double fx, double fy) {
        using (var bmp = new System.Drawing.Bitmap(file)) {
            int x = Math.Min(bmp.Width - 1, (int)(fx * bmp.Width));
            int y = Math.Min(bmp.Height - 1, (int)(fy * bmp.Height));
            return bmp.GetPixel(x, y).ToArgb() & 0xFFFFFF;
        }
    }

    // Pixels within `tol` of a color (each of r, g, b), every other one across and down.
    public static long CountNear(string file, int r, int g, int b, int tol) {
        using (var bmp = new System.Drawing.Bitmap(file)) {
            long n = 0;
            for (int y = 0; y < bmp.Height; y += 2)
                for (int x = 0; x < bmp.Width; x += 2) {
                    var c = bmp.GetPixel(x, y);
                    if (Math.Abs(c.R - r) <= tol && Math.Abs(c.G - g) <= tol && Math.Abs(c.B - b) <= tol) n++;
                }
            return n;
        }
    }

    // Whether a strongly red pixel lies within `radius` px of a point (fractions).
    public static bool RedNear(string file, double fx, double fy, int radius) {
        using (var bmp = new System.Drawing.Bitmap(file)) {
            int cx = (int)(fx * bmp.Width), cy = (int)(fy * bmp.Height);
            for (int y = Math.Max(0, cy - radius); y <= Math.Min(bmp.Height - 1, cy + radius); y++)
                for (int x = Math.Max(0, cx - radius); x <= Math.Min(bmp.Width - 1, cx + radius); x++) {
                    var c = bmp.GetPixel(x, y);
                    if (c.R > 200 && c.G < 120 && c.B < 120) return true;
                }
            return false;
        }
    }
}
'@ -ReferencedAssemblies (@(
    [System.Drawing.Bitmap].Assembly.Location,
    [System.Drawing.Rectangle].Assembly.Location
) | Select-Object -Unique)

# Whether the PNG's color at a point (fractions across and down) is within 3 of each of
# r, g, b. Returns $true, or what it found.
function Test-ColorAt {
    param([string]$File, [double]$X, [double]$Y, [int]$R, [int]$G, [int]$B)
    if (-not $File) { return 'no screenshot' }
    $c = [SeraphimTestWin32]::ColorAt($File, $X, $Y)
    $cr = ($c -shr 16) -band 255; $cg = ($c -shr 8) -band 255; $cb = $c -band 255
    if ([math]::Abs($cr - $R) -le 3 -and [math]::Abs($cg - $G) -le 3 -and [math]::Abs($cb - $B) -le 3) { return $true }
    return "found $cr,$cg,$cb, expected $R,$G,$B"
}

# Whether a PNG is all black: every pixel looked at, in steps of one (a grid line is 1 px).
function Test-AllBlack {
    param([string]$File)
    return [SeraphimTestWin32]::CountLit($File, 1) -eq 0
}

# Seraphim's main window, found once: later its Show panel may float in one of its own.
$AppWindow = [IntPtr]::Zero
function Get-AppWindow {
    param([System.Diagnostics.Process]$Process)
    if ($script:AppWindow -eq [IntPtr]::Zero) {
        $Process.Refresh()
        $script:AppWindow = $Process.MainWindowHandle
    }
    return $script:AppWindow
}

# The main window's width and height in pixels, or $null.
function Get-AppSize {
    param([System.Diagnostics.Process]$Process)
    $h = Get-AppWindow $Process
    $r = New-Object SeraphimTestWin32+RECT
    if ($h -eq [IntPtr]::Zero -or -not [SeraphimTestWin32]::GetWindowRect($h, [ref]$r)) { return $null }
    return [pscustomobject]@{ W = $r.Right - $r.Left; H = $r.Bottom - $r.Top; X = $r.Left; Y = $r.Top }
}

# Seraphim's own window as it looks now, whatever covers it: Windows draws the window itself
# (2 = with what the graphics card drew); where that comes out black, a copy of the screen.
function Save-AppShot {
    param([System.Diagnostics.Process]$Process, [string]$Name)
    $size = Get-AppSize $Process
    if (-not $size -or $size.W -le 0 -or $size.H -le 0) { return $null }
    $h = Get-AppWindow $Process
    $file = Join-Path $Out ("app-{0}.png" -f $Name)
    $bmp = New-Object System.Drawing.Bitmap $size.W, $size.H
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $dc = $g.GetHdc()
        try { $drawn = [SeraphimTestWin32]::PrintWindow($h, $dc, 2) } finally { $g.ReleaseHdc($dc) }
        $bmp.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
        if (-not $drawn -or (Test-AllBlack $file)) {
            [SeraphimTestWin32]::SetForegroundWindow($h) | Out-Null
            Start-Sleep -Milliseconds 400
            $g.CopyFromScreen($size.X, $size.Y, 0, 0, $bmp.Size)
            $bmp.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
        }
    } finally {
        $g.Dispose(); $bmp.Dispose()
    }
    return $file
}

# --- Starting and stopping the app ------------------------------------------------------

$Started = $null
function Wait-ForApp {
    $until = (Get-Date).AddSeconds($StartTimeoutSec)
    while ((Get-Date) -lt $until) {
        if (Get-State) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

# Whatever goes wrong from here is a failed check in the report, never the end of the
# run: the checks that can still run do, and the report, logs and zip are always made.
$CanRun = $true
$Before = $null
$AppProcess = $null
Check 'seraphim.exe and seraphim-cli.exe are found' {
    if ($BinDir) { $true } else { 'not found; pass -Bin <folder>' }
}
if (-not $BinDir) { $CanRun = $false }

if ($CanRun) {
    $startError = $null
    try {
        if ($Demo) {
            $Started = Start-Process -FilePath $App -ArgumentList '--demo' -PassThru
            $DemoPids.Add($Started.Id)
        } elseif (-not (Get-State)) {
            $Started = Start-Process -FilePath $App -PassThru
        }
    } catch {
        $startError = $_.Exception.Message
    }
    Check 'seraphim.exe starts' { if ($startError) { $startError } else { $true } }
    $answered = (-not $startError) -and (Wait-ForApp)
    Check "Seraphim answers within $StartTimeoutSec s" { if ($answered) { $true } else { 'no answer' } }
    if ($answered) {
        $AppProcess = if ($Started) { $Started } else { Get-Process -Name 'seraphim' | Select-Object -First 1 }
        $Before = Get-State
        $Before | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $Out 'state-before.json')
    } else {
        $CanRun = $false
    }
}

# The screens the checks use: never the main display while another is connected (someone
# works there), the least in use first, then one for the audience first. With one
# secondary display, both are that one; with a single display, both are the main one.
# Every one touched is put back as it was at the end.
$A = 0
$B = 0
$AHeld = $false
if ($CanRun) {
    # Sections in Preview holding something (`waiting`; an older Seraphim's `state` has
    # only `preview`, every section switched to Preview) count double: the checks would
    # replace what waits there. An empty one in Preview only has its switch put back.
    $heldOf = {
        param($x)
        $list = if ($x.PSObject.Properties['waiting']) { $x.waiting } else { $x.preview }
        @($(if ($list) { $list } else { @() }) | Where-Object { $_ })
    }
    $previewOf = { param($x) @($(if ($x.preview) { $x.preview } else { @() }) | Where-Object { $_ }) }
    $inUse = { param($x) [int][bool]$x.blackout + [int][bool]$x.pattern + [int][bool]$x.media + [int][bool]$x.clock + [int][bool]$x.message + [int][bool]$x.mask + 2 * @(& $heldOf $x).Count }
    # `state` doesn't say which display is the main one; `displays` does.
    $listed = Invoke-Cli @('displays')
    $main = @()
    if ($listed.Code -eq 0 -and $listed.Json) {
        $main = @($listed.Json.displays | Where-Object { $_.primary } | ForEach-Object { [int]$_.number })
    }
    Check 'displays says which display is the main one' { if ($main.Count -gt 0) { $true } else { 'none is marked primary' } }
    $Free = @($Before.screens | Sort-Object -Property @{ Expression = { [int]($main -contains [int]$_.number) } }, @{ Expression = { & $inUse $_ } }, @{ Expression = { [int](-not $_.audience) } })
    $secondary = @($Free | Where-Object { $main -notcontains [int]$_.number })
    if ($secondary.Count -gt 0) { $Free = $secondary }
    Check 'Seraphim reports a screen to test on' { if ($Free.Count -gt 0) { $true } else { 'no screens' } }
    if ($Free.Count -gt 0) {
        $A = [int]$Free[0].number
        $B = if ($Free.Count -gt 1) { [int]$Free[1].number } else { $A }
        # Real screens with a section in Preview: the checks that set patterns and
        # timers would replace it, so they're left out there.
        $AHeld = (-not $Demo) -and @(& $heldOf $Free[0]).Count -gt 0
        if (-not $Demo) {
            Write-Host ("Testing on monitor(s) {0}: patterns, blackouts and a countdown for a few seconds each, then each is put back as it was." -f (($A, $B | Select-Object -Unique) -join ', '))
        }
    } else {
        $CanRun = $false
    }
}

# Puts every screen the checks touched back as it was.
function Restore-Screens {
    foreach ($n in ($A, $B | Select-Object -Unique)) {
        $was = Get-Screen $Before $n
        # Sections in Preview before: `state` leaves them out of pattern and clock, so
        # they're left alone here (setting or clearing them would replace what waits).
        $held = @(& $heldOf $was)
        Invoke-Cli @('blackout', "$n", $(if ($was.blackout) { 'on' } else { 'off' })) | Out-Null
        if ($held -notcontains 'pattern') {
            Invoke-Cli @('pattern', "$n", $(if ($was.pattern) { $was.pattern } else { 'none' })) | Out-Null
        }
        Invoke-Cli @('audience', "$n", $(if ($was.audience) { 'on' } else { 'off' })) | Out-Null
        if (-not $was.clock -and $held -notcontains 'timer') { Invoke-Cli @('timer', "$n", 'off') | Out-Null }
        if (-not $was.message -and $held -notcontains 'timer') { Invoke-Cli @('timer', "$n", 'message') | Out-Null }
        # Where the Preview / Live checks ran, what they left in Preview goes Live: after the
        # changes above, so nothing they set shows on the way. Then every section that was
        # in Preview before (holding something or empty) goes back to it.
        if ($n -eq $A -and -not $AHeld) { Invoke-Cli @('live', "$n", 'all', 'on') | Out-Null }
        foreach ($section in @(& $previewOf $was)) {
            Invoke-Cli @('live', "$n", $section, 'off') | Out-Null
        }
    }
    # Preview back off if the checks switched it on.
    if ($script:PreviewWasOff) {
        Invoke-Cli @('preview', 'off') | Out-Null
        $script:PreviewWasOff = $false
    }
}

# --- The checks -------------------------------------------------------------------------

if ($CanRun) {
try {
    Check 'CLI answers with its version' {
        $r = Invoke-Cli @('version')
        if ($r.Code -eq 0 -and $r.Json.seraphim) { $true } else { "exit $($r.Code)" }
    }
    Check 'displays lists every screen state knows' {
        $r = Invoke-Cli @('displays')
        if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
        if (@($r.Json.displays).Count -ge @($Before.screens).Count) { $true } else { 'fewer displays than screens' }
    }
    Check 'state says which mode it is' {
        if ([bool]$Before.demo -eq $Demo) { $true } else { "demo is $($Before.demo)" }
    }
    Check 'state has every field scripts read (screens, sounds, music, waiting)' {
        $missing = @(@('version', 'update', 'show_panel', 'screens', 'virtual_screens', 'sounds', 'music', 'sync_offset_ms', 'sync_screens', 'preview_on', 'queued', 'media') | Where-Object { -not $Before.PSObject.Properties[$_] })
        $s = @($Before.screens)[0]
        $missing += @('preview', 'waiting', 'blackout', 'pattern', 'clock', 'message', 'mask', 'media', 'media_info', 'audience', 'primary') | Where-Object { -not $s.PSObject.Properties[$_] }
        if ($missing) { "missing: $($missing -join ', ')" } else { $true }
    }

    # The CLI on its own (reads only; nothing changes).
    Check 'help lists every command' {
        $psiOut = (Invoke-Cli @('help')).Out
        $missing = @('displays', 'watch', 'profiles', 'queue', 'validate', 'edid', 'projector', 'panic', 'blackout others', 'pattern', 'media', 'mask', 'clear', 'cue', 'volume', 'mute', 'sync settings', 'focus', 'maximize_across', 'watch show', 'audience', 'timer', 'sound 0', 'sound stop all', 'sync offset', 'live', 'preview', 'profile load', 'state', 'screenshot', 'cameras', 'camera [<name>]', 'profile save', 'profile delete', 'reset', 'restart', 'quit', 'identify', 'demo-display', 'window', 'setting', 'brightness', 'contrast', 'update check', 'completions powershell', 'version') | Where-Object { $psiOut -notmatch [regex]::Escape($_) }
        if ($missing) { "not in help: $($missing -join ', ')" } else { $true }
    }
    Check 'displays as a table: a line per display' {
        $r = Invoke-Cli @('--format', 'table', 'displays')
        if ($r.Code -ne 0) { return "exit $($r.Code)" }
        $rows = @($r.Out -split "`r?`n" | Where-Object { $_.Trim() })
        # A header line, then a line per monitor (at least).
        if ($rows.Count -gt @($Before.screens).Count) { $true } else { "$($rows.Count) lines for $(@($Before.screens).Count) monitors" }
    }
    Check "edid ${A}: decoded, checksum right, the same by number and by id" {
        $byNumber = Invoke-Cli @('edid', "$A")
        if ($byNumber.Code -ne 0) { return "exit $($byNumber.Code): $($byNumber.Error)" }
        if (-not $byNumber.Json.decoded) { return 'nothing decoded' }
        if (-not $byNumber.Json.decoded.checksum_ok) { return 'checksum wrong' }
        $byId = Invoke-Cli @('edid', (Get-Screen $Before $A).id)
        if ($byId.Json.hex -ne $byNumber.Json.hex) { return 'by id differs' }
        $true
    }
    Check 'edid of an unknown monitor is not found (exit 3)' {
        $r = Invoke-Cli @('edid', '99')
        if ($r.Code -eq 3) { $true } else { "exit $($r.Code)" }
    }
    Check 'profiles lists the saved profiles' {
        $r = Invoke-Cli @('profiles')
        if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
        if ($null -eq $r.Json.PSObject.Properties['profiles']) { return 'no profiles field' }
        $true
    }
    # Demo: a setup saved for these checks, and deleted after them. The demo keeps its setups
    # in a folder of its own, which the CLI is told of.
    $testSetup = 'Seraphim Test'
    $setupData = @()
    if ($Demo) {
        $setupData = @('--data', (Get-DemoDir $Started.Id | Select-Object -Last 1))
        Check 'profile save keeps the displays as they are; again only with --replace (exit 4)' {
            $r = Invoke-Cli @('profile', 'save', 'Seraphim Test')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            $r = Invoke-Cli @('profile', 'save', 'Seraphim Test')
            if ($r.Code -ne 4) { return "a second time: exit $($r.Code)" }
            $r = Invoke-Cli @('profile', 'save', 'Seraphim Test', '--replace')
            if ($r.Code -ne 0) { return "--replace: exit $($r.Code): $($r.Error)" }
            $names = @((Invoke-Cli ($setupData + 'profiles')).Json.profiles | ForEach-Object { $_.name })
            if ($names -contains $testSetup) { $true } else { "profiles lists: $($names -join ', ')" }
        }
    }
    $saved = @((Invoke-Cli ($setupData + 'profiles')).Json.profiles)
    $firstProfile = if ($Demo) { $saved | Where-Object { $_.name -eq $testSetup } | Select-Object -First 1 } else { $saved | Select-Object -First 1 }
    if ($firstProfile) {
        $pname = $firstProfile.name
        Check "queue '$pname' says what loading it would change" {
            $r = Invoke-Cli ($setupData + @('queue', $pname))
            if ($r.Code -eq 0) { $true } else { "exit $($r.Code): $($r.Error)" }
        }
        Check "validate '$pname': Windows answers (0 accepted, 5 refused)" {
            $r = Invoke-Cli ($setupData + @('validate', $pname))
            if ($r.Code -in 0, 5) { $true } else { "exit $($r.Code): $($r.Error)" }
        }
    } elseif (-not $Demo) {
        Skip 'queue and validate a profile' 'no setups saved; save one in Manage Setups to run them'
    }
    if ($Demo) {
        Check 'profile load takes the saved setup; profile delete removes it, once (exit 3)' {
            $r = Invoke-Cli @('profile', 'load', 'seraphim test')
            if ($r.Code -ne 0) { return "load: exit $($r.Code): $($r.Error)" }
            Invoke-Cli @('reset', 'queue') | Out-Null
            $r = Invoke-Cli @('profile', 'delete', 'Seraphim Test')
            if ($r.Code -ne 0) { return "delete: exit $($r.Code): $($r.Error)" }
            $names = @((Invoke-Cli ($setupData + 'profiles')).Json.profiles | ForEach-Object { $_.name })
            if ($names -contains $testSetup) { return 'still listed' }
            $r = Invoke-Cli @('profile', 'delete', 'Seraphim Test')
            if ($r.Code -eq 3) { $true } else { "deleted twice: exit $($r.Code)" }
        }
    }
    Check 'queue of an unknown profile is not found (exit 3)' {
        $r = Invoke-Cli @('queue', 'no such profile here')
        if ($r.Code -eq 3) { $true } else { "exit $($r.Code)" }
    }
    Check 'watch reports the displays at once' {
        $line = Invoke-CliFirstLine @('watch') 15
        if (-not $line) { return 'no line within 15 s' }
        $j = $line | ConvertFrom-Json
        if ($j.event -ne 'displays') { return "event '$($j.event)'" }
        if (@($j.displays).Count -lt @($Before.screens).Count) { return 'fewer displays than screens' }
        $true
    }
    Check 'watch show tells the show at once' {
        $line = Invoke-CliFirstLine @('watch', 'show') 15
        if (-not $line) { return 'no line within 15 s' }
        $j = $line | ConvertFrom-Json
        if ($j.event -ne 'show') { return "event '$($j.event)'" }
        if (@($j.data.screens).Count -eq @($Before.screens).Count) { $true } else { 'not every screen' }
    }
    Check 'state as a table: a line per screen' {
        $r = Invoke-Cli @('--format', 'table', 'state')
        if ($r.Code -ne 0) { return "exit $($r.Code)" }
        $rows = @($r.Out -split "`r?`n" | Where-Object { $_ -match '^(\d+|[A-P])  ' })
        $want = @($Before.screens).Count + @($Before.virtual_screens | Where-Object { $_ }).Count
        if ($rows.Count -eq $want) { $true } else { "$($rows.Count) lines for $want screens" }
    }
    Check 'setting reads every setting, and one by its name' {
        $all = Invoke-Cli @('setting')
        if ($all.Code -ne 0) { return "exit $($all.Code): $($all.Error)" }
        $missing = @('hide_from_capture', 'maximize_across', 'check_updates', 'update_channel', 'start_with_windows', 'remember_geometry', 'widget_transparent', 'windows_follow', 'fade_ms', 'timer_warning_min', 'keep_awake') | Where-Object { -not $all.Json.data.PSObject.Properties[$_] }
        if ($missing) { return "missing: $($missing -join ', ')" }
        $one = Invoke-Cli @('setting', 'fade_ms')
        if ($one.Json.data.fade_ms -eq $all.Json.data.fade_ms) { $true } else { 'fade_ms differs' }
    }
    Check 'completions powershell is a script PowerShell can read' {
        $r = Invoke-Cli @('completions', 'powershell')
        if ($r.Code -ne 0) { return "exit $($r.Code)" }
        $null = [scriptblock]::Create($r.Out)
        if ($r.Out -match 'Register-ArgumentCompleter') { $true } else { 'no completer in it' }
    }
    Check 'no command at all prints the help' {
        $r = Invoke-Cli @()
        if ($r.Code -eq 0 -and $r.Out -match 'Usage: seraphim-cli') { $true } else { "exit $($r.Code)" }
    }
    # Words the CLI turns away by itself: none reaches Seraphim, a projector or the network.
    foreach ($bad in @(
        @('setting', 'no_such_setting'), @('displays', '--front'), @('state', '--replace'), @('state', '--wait'),
        @('displays', '--start'), @('profiles', '--ddc'), @('--format', 'xml', 'displays'), @('completions', 'bash'),
        @('projector'), @('projector', '192.168.1.40', 'dance'), @('mask', '1', '0:0'),
        @('media', '1', 'fit', 'sideways'), @('media', '1', 'size', '5000'), @('media', '1', 'seek', '1:75'),
        @('volume', '101'), @('brightness', '1', '101'), @('cue', 'lunch'), @('window', 'sideways'),
        @('focus', 'all', 'timer'), @('clear', '1', 'clock'), @('timer', '1', 'message', '- a dash first')
    )) {
        Check "'$($bad -join ' ')' is a usage error (exit 2)" {
            $r = Invoke-Cli $bad
            if ($r.Code -eq 2) { $true } else { "exit $($r.Code)" }
        }
    }
    Check 'projector: an address off the local network is refused, nothing sent (exit 2)' {
        $r = Invoke-Cli @('projector', '8.8.8.8')
        if ($r.Code -eq 2) { $true } else { "exit $($r.Code): $($r.Error)" }
    }
    Check 'a near miss says what was meant' {
        $r = Invoke-Cli @('projecter')
        if ($r.Code -eq 2 -and $r.Error -match 'did you mean projector') { $true } else { "exit $($r.Code): $($r.Error)" }
    }
    Check 'an error as a table is a plain line' {
        $r = Invoke-Cli @('--format', 'table', 'dance')
        if ($r.Error -eq 'error: unknown command dance') { $true } else { $r.Error }
    }
    if (-not $Demo) {
        Check 'displays --ddc answers (brightness and contrast where DDC/CI works)' {
            $r = Invoke-Cli @('displays', '--ddc')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            $true
        }
    }
    if ($Demo) { $null = Save-AppShot $AppProcess '01-start' }

    # Blackout.
    Check "blackout $A on" {
        $r = Invoke-Cli @('blackout', "$A", 'on')
        if ($r.Code -ne 0) { return "exit $($r.Code)" }
        if ((Get-Screen (Get-State) $A).blackout) { $true } else { 'state says not blacked out' }
    }
    $shot = Save-ScreenShot $A 'blackout'
    Check "screen $A is black while blacked out" { if (Test-AllBlack $shot) { $true } else { 'not black' } } $shot
    Check "blackout $A toggled on, then off" {
        # From off: the check above left it on.
        Invoke-Cli @('blackout', "$A", 'off') | Out-Null
        Invoke-Cli @('blackout', "$A", 'toggle') | Out-Null
        if (-not (Get-Screen (Get-State) $A).blackout) { return 'not black after a toggle' }
        Invoke-Cli @('blackout', "$A", 'toggle') | Out-Null
        if ((Get-Screen (Get-State) $A).blackout) { 'still black after a second toggle' } else { $true }
    }
    Check "blackout $A off" {
        Invoke-Cli @('blackout', "$A", 'off') | Out-Null
        if (-not (Get-Screen (Get-State) $A).blackout) { $true } else { 'still blacked out' }
    }

    if ($AHeld) {
        Skip "patterns on $A" "screen $A has something waiting in Next ($((& $heldOf (Get-Screen $Before $A)) -join ', ')), which they'd replace; clear it in the Show panel to run them"
    } else {
        # Patterns: every one, by its CLI name (black is checked to be all black below).
        foreach ($p in 'sync', 'grid', 'color_bars', 'white', 'gray', 'charuco', 'noise') {
            Check "pattern $p on $A" {
                $r = Invoke-Cli @('pattern', "$A", $p)
                if ($r.Code -ne 0) { return "exit $($r.Code)" }
                $now = (Get-Screen (Get-State) $A).pattern
                if ($now -eq $p) { $true } else { "state says $now" }
            }
            $shot = Save-ScreenShot $A "pattern-$p"
            Check "screen $A shows $p (not black)" { if (-not (Test-AllBlack $shot)) { $true } else { 'all black' } } $shot
        }
        # Noise: every pixel black or white at random, so about half are lit (checked
        # on every pixel; a scaled or blurred picture would be gray, all lit).
        $shot = Get-ChildItem -Path $Out -Filter '*pattern-noise*.png' | Select-Object -First 1 -ExpandProperty FullName
        Check 'noise is black and white pixels, about half each' {
            if (-not $shot) { return 'no screenshot' }
            $lit = [SeraphimTestWin32]::CountLit($shot, 1)
            $bmp = New-Object System.Drawing.Bitmap $shot
            try { $all = [long]$bmp.Width * $bmp.Height } finally { $bmp.Dispose() }
            $share = $lit / [double]$all
            if ($share -gt 0.4 -and $share -lt 0.6) { $true } else { 'lit share {0:N2}' -f $share }
        } $shot
        # Color bars: SMPTE RP 219, drawn from assets\patterns\02_color-bars.svg: the 40 % gray
        # side, the 75 % white and blue bars, the 100 % cyan below, the 15 % gray bottom side.
        $shot = Join-Path $Out ('screen-{0}-pattern-color_bars.png' -f $A)
        if (-not (Test-Path $shot)) { $shot = Get-ChildItem -Path $Out -Filter '*pattern-color_bars*.png' | Select-Object -First 1 -ExpandProperty FullName }
        # The demo's projectors (2 and 3) are joined: each shows 2016 px of one picture 3840 wide,
        # overlapping by 192, so only the points on this one's part are looked at.
        $from = 0.0
        $width = 1.0
        if ($Demo -and @(2, 3) -contains $A) {
            $width = 2016 / 3840
            if ($A -eq 3) { $from = 1824 / 3840 }
        }
        Check 'color bars are SMPTE: gray sides, 75 % bars' {
            foreach ($t in @(@(0.06, 0.3, 102, 102, 102), @(0.17, 0.3, 191, 191, 191), @(0.84, 0.3, 0, 0, 191), @(0.94, 0.3, 102, 102, 102), @(0.06, 0.62, 0, 255, 255), @(0.94, 0.62, 0, 0, 255), @(0.06, 0.9, 38, 38, 38), @(0.94, 0.9, 38, 38, 38))) {
                $x = ($t[0] - $from) / $width
                if ($x -lt 0 -or $x -ge 1) { continue }
                $r = Test-ColorAt $shot $x $t[1] $t[2] $t[3] $t[4]
                if ($r -ne $true) { return "at $($t[0]),$($t[1]): $r" }
            }
            $true
        } $shot
        # ChArUco: a chessboard of black squares and markers on white, a third to two
        # fifths of it lit (white squares less their markers, and the margin).
        $shot = Get-ChildItem -Path $Out -Filter '*pattern-charuco*.png' | Select-Object -First 1 -ExpandProperty FullName
        Check 'charuco is a board about a third lit' {
            if (-not $shot) { return 'no screenshot' }
            $lit = [SeraphimTestWin32]::CountLit($shot, 1)
            $bmp = New-Object System.Drawing.Bitmap $shot
            try { $all = [long]$bmp.Width * $bmp.Height } finally { $bmp.Dispose() }
            $share = $lit / [double]$all
            if ($share -gt 0.28 -and $share -lt 0.5) { $true } else { 'lit share {0:N2}' -f $share }
        } $shot
        Check "pattern black on $A" {
            $r = Invoke-Cli @('pattern', "$A", 'black')
            if ($r.Code -ne 0) { return "exit $($r.Code)" }
            $now = (Get-Screen (Get-State) $A).pattern
            if ($now -eq 'black') { $true } else { "state says $now" }
        }
        $shot = Save-ScreenShot $A 'pattern-black'
        Check "screen $A is all black on the black pattern" { if (Test-AllBlack $shot) { $true } else { 'not black' } } $shot
        Check 'red (not a pattern) is refused (exit 3)' {
            $r = Invoke-Cli @('pattern', "$A", 'red')
            if ($r.Code -eq 3) { $true } else { "exit $($r.Code)" }
        }
        Check 'an unknown pattern is refused (exit 3)' {
            $r = Invoke-Cli @('pattern', "$A", 'no_such_pattern')
            if ($r.Code -eq 3) { $true } else { "exit $($r.Code)" }
        }
        # Preview and Live: a section in Preview keeps showing what the screen shows (it
        # starts empty, for what comes next) and goes Live again. Preview
        # is off by default (everything Live), so it's switched on here and back off in
        # Restore-Screens.
        if (-not (Get-State).preview_on) {
            $r = Invoke-Cli @('preview', 'on')
            if ($r.Code -eq 0) { $script:PreviewWasOff = $true }
        }
        Check "preview on lets sections wait in Next" {
            if ((Get-State).preview_on) { $true } else { 'Next is still off' }
        }
        Check "live $A pattern off puts the pattern in Next (the screen keeps showing it)" {
            Invoke-Cli @('live', "$A", 'pattern', 'off') | Out-Null
            $s = Get-Screen (Get-State) $A
            if ($s.pattern -and (@($s.preview) -contains 'pattern')) { $true } else { "pattern '$($s.pattern)', preview '$(@($s.preview) -join ',')'" }
        }
        Check "live $A pattern on takes it out of Next" {
            Invoke-Cli @('live', "$A", 'pattern', 'on') | Out-Null
            $s = Get-Screen (Get-State) $A
            if ($s.pattern -and @($s.preview) -notcontains 'pattern') { $true } else { "pattern '$($s.pattern)', preview '$(@($s.preview) -join ',')'" }
        }
        Check "live $A all off, then all on" {
            Invoke-Cli @('live', "$A", 'all', 'off') | Out-Null
            $s = Get-Screen (Get-State) $A
            if (-not $s.pattern) { return 'all off: the pattern left the screen' }
            if (@($s.preview) -notcontains 'pattern') { return 'all off: the pattern is not in Next' }
            Invoke-Cli @('live', "$A", 'all', 'on') | Out-Null
            $s = Get-Screen (Get-State) $A
            if (-not $s.pattern) { return 'all on: the pattern is gone' }
            if (@($s.preview | Where-Object { $_ }).Count -gt 0) { "all on: still in Next: $(@($s.preview) -join ',')" } else { $true }
        }
        Check 'an unknown section is a usage error (exit 2)' {
            $r = Invoke-Cli @('live', "$A", 'clock', 'on')
            if ($r.Code -eq 2) { $true } else { "exit $($r.Code)" }
        }
        foreach ($sec in 'timer', 'media', 'mask', 'pattern') {
            Check "live $A $sec off puts it in Next, toggle puts it back" {
                Invoke-Cli @('live', "$A", $sec, 'off') | Out-Null
                if (@((Get-Screen (Get-State) $A).preview) -notcontains $sec) { return 'not in Next' }
                Invoke-Cli @('live', "$A", $sec, 'toggle') | Out-Null
                if (@((Get-Screen (Get-State) $A).preview) -contains $sec) { 'still in Next' } else { $true }
            }
        }
        Check "pattern none on $A" {
            Invoke-Cli @('pattern', "$A", 'none') | Out-Null
            if (-not (Get-Screen (Get-State) $A).pattern) { $true } else { 'pattern still on' }
        }
    }

    # The soundboard's Loop and the Sync offset, from the CLI, read back in `state` (demo
    # only: on real screens they're someone's settings).
    if ($Demo) {
        # `reset`, a script's known start (demo only: on real screens it would throw away
        # the user's Queue and lift their blackouts).
        Check 'state reports the Queue (queued)' {
            $st = Get-State
            if ($null -ne $st.PSObject.Properties['queued']) { $true } else { 'no queued field' }
        }
        Check 'reset blackouts lifts them (the panic too) and leaves Next alone' {
            Invoke-Cli @('pattern', "$A", 'grid') | Out-Null
            Invoke-Cli @('live', "$A", 'pattern', 'off') | Out-Null
            Invoke-Cli @('panic', 'on') | Out-Null
            Invoke-Cli @('blackout', "$A", 'on') | Out-Null
            $r = Invoke-Cli @('reset', 'blackouts')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            $st = Get-State
            $black = @($st.screens | Where-Object { $_.blackout } | ForEach-Object { $_.number })
            if ($black.Count -gt 0) { return "still black: $($black -join ', ')" }
            if (@(& $previewOf (Get-Screen $st $A)) -notcontains 'pattern') { return 'the pattern in Next went too' }
            $true
        }
        Check 'reset (all) throws away what waits in Next and empties the Queue' {
            Invoke-Cli @('blackout', "$A", 'on') | Out-Null
            $r = Invoke-Cli @('reset')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            $st = Get-State
            $s = Get-Screen $st $A
            if ($s.blackout) { return 'still black' }
            # The pattern the screen shows stays on it; only what waited goes, and Preview empties.
            if (@(& $previewOf $s).Count -gt 0) { return "Next still holds '$(@(& $previewOf $s) -join ',')'" }
            if ($st.queued -ne 0) { return "$($st.queued) change(s) still queued" }
            $true
        }
        # When the checks above failed, the grid may still be Live; it would cover the
        # timer checks' countdown and fail them too.
        Invoke-Cli @('pattern', "$A", 'none') | Out-Null
        Check 'reset screens is refused (exit 2)' {
            $r = Invoke-Cli @('reset', 'screens')
            if ($r.Code -eq 2) { $true } else { "exit $($r.Code)" }
        }
        Check 'sound 4 loop on, then off (refused while button 4 is empty)' {
            $r = Invoke-Cli @('sound', '4', 'loop', 'on')
            # The demo's own sounds folder may have nothing on button 4: then it's refused.
            if ($r.Code -eq 3) { return $true }
            if (@((Get-State).sounds.looping) -notcontains 4) { return 'not looping' }
            Invoke-Cli @('sound', '4', 'loop', 'off') | Out-Null
            if (@((Get-State).sounds.looping) -contains 4) { 'still looping' } else { $true }
        }
        # The waiting music: the demo plays no sound, so only that the words are taken.
        Check 'sound 0 play, shuffle and stop are accepted' {
            foreach ($w in @(@('sound', '0', 'play'), @('sound', '0', 'shuffle'), @('sound', '0', 'stop'))) {
                $r = Invoke-Cli $w
                if ($r.Code -ne 0) { return "$($w -join ' '): exit $($r.Code)" }
            }
            $true
        }
        Check 'sound 0 loop is refused (exit 2)' {
            $r = Invoke-Cli @('sound', '0', 'loop')
            if ($r.Code -eq 2) { $true } else { "exit $($r.Code)" }
        }
        Check 'sync offset -0.12, then 0' {
            Invoke-Cli @('sync', 'offset', '-0.12') | Out-Null
            if ((Get-State).sync_offset_ms -ne -120) { return "offset $((Get-State).sync_offset_ms)" }
            Invoke-Cli @('sync', 'offset', '0') | Out-Null
            if ((Get-State).sync_offset_ms -eq 0) { $true } else { 'not back to 0' }
        }
        Check "blackout others $A, then back" {
            Invoke-Cli @('blackout', 'others', "$A", 'on') | Out-Null
            $st = Get-State
            if ((Get-Screen $st $A).blackout) { return "$A went black too" }
            $others = @($st.screens | Where-Object { $_.number -ne [int]$A })
            if ($others | Where-Object { -not $_.blackout }) { return 'another screen still showing' }
            Invoke-Cli @('blackout', 'others', "$A", 'off') | Out-Null
            if (@((Get-State).screens | Where-Object { $_.blackout }).Count -eq 0) { $true } else { 'still black' }
        }
        Check "media $A off is accepted" {
            $r = Invoke-Cli @('media', "$A", 'off')
            if ($r.Code -eq 0) { $true } else { "exit $($r.Code)" }
        }
        Check 'update check and update are refused in the demo (exit 4)' {
            $check = (Invoke-Cli @('update', 'check')).Code
            $update = (Invoke-Cli @('update')).Code
            if ($check -eq 4 -and $update -eq 4) { $true } else { "exit $check, $update" }
        }
        Check 'media 9 is refused (exit 2)' {
            $r = Invoke-Cli @('media', "$A", '9')
            if ($r.Code -eq 2) { $true } else { "exit $($r.Code)" }
        }
        # The Media section has four places: 0 and 5 aren't any.
        foreach ($n in 0, 5) {
            Check "media $A $n is refused (exit 2)" {
                $r = Invoke-Cli @('media', "$A", "$n")
                if ($r.Code -eq 2) { $true } else { "exit $($r.Code)" }
            }
        }
        Check 'sync offset 0.9 is refused (exit 2)' {
            $r = Invoke-Cli @('sync', 'offset', '0.9')
            if ($r.Code -eq 2) { $true } else { "exit $($r.Code)" }
        }

        # The commands that change the whole of Seraphim, or screens other than the ones
        # tested on: the demo's only.
        Check 'panic on blacks out the audience screens only; off brings them back' {
            $marked = @((Get-State).screens | Where-Object { $_.audience } | ForEach-Object { [int]$_.number })
            Invoke-Cli @('panic', 'on') | Out-Null
            $black = @((Get-State).screens | Where-Object { $_.blackout } | ForEach-Object { [int]$_.number })
            Invoke-Cli @('panic', 'off') | Out-Null
            $left = @((Get-State).screens | Where-Object { $_.blackout })
            if ($marked.Count -eq 0) { return 'the demo marks no audience screen' }
            if (($black -join ',') -ne ($marked -join ',')) { return "black: $($black -join ','), marked: $($marked -join ',')" }
            if ($left.Count -eq 0) { $true } else { 'still black after off' }
        }
        Check "mask $A 2.39:1, its bars white, then off" {
            foreach ($w in @(@('mask', "$A", '2.39:1'), @('mask', "$A", 'white', 'on'), @('mask', "$A", 'white', 'off'))) {
                $r = Invoke-Cli $w
                if ($r.Code -ne 0) { return "$($w -join ' '): exit $($r.Code)" }
            }
            if (-not (Get-Screen (Get-State) $A).mask) { return 'no mask' }
            Invoke-Cli @('mask', "$A", 'off') | Out-Null
            if ((Get-Screen (Get-State) $A).mask) { 'still masked' } else { $true }
        }
        Check "clear $A one section, then all of them; a blackout stays" {
            Invoke-Cli @('pattern', "$A", 'grid') | Out-Null
            Invoke-Cli @('timer', "$A", 'message', 'Hello') | Out-Null
            Invoke-Cli @('blackout', "$A", 'on') | Out-Null
            Invoke-Cli @('clear', "$A", 'pattern') | Out-Null
            $s = Get-Screen (Get-State) $A
            if ($s.pattern) { return 'the pattern stayed' }
            if ($s.message -ne 'Hello') { return 'the message went with the pattern' }
            Invoke-Cli @('clear', "$A") | Out-Null
            $s = Get-Screen (Get-State) $A
            Invoke-Cli @('blackout', "$A", 'off') | Out-Null
            if ($s.message) { return 'the message stayed' }
            if ($s.blackout) { $true } else { 'the blackout went too' }
        }
        Check 'a message that starts with a dash, after --' {
            $r = Invoke-Cli @('timer', "$A", 'message', '--', '- 5 min left -')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            $m = (Get-Screen (Get-State) $A).message
            Invoke-Cli @('timer', "$A", 'message') | Out-Null
            if ($m -eq '- 5 min left -') { $true } else { "message is '$m'" }
        }
        Check 'media settings are taken; pause and seek need a video (exit 4)' {
            foreach ($w in @(@('media', "$A", 'fit', 'cover'), @('media', "$A", 'size', '50'), @('media', "$A", 'size', '100'), @('media', "$A", 'loop', 'on'), @('media', "$A", 'mute', 'off'), @('media', "$A", 'volume', '80'), @('media', "$A", 'white', 'on'), @('media', "$A", 'white', 'off'))) {
                $r = Invoke-Cli $w
                if ($r.Code -ne 0) { return "$($w -join ' '): exit $($r.Code): $($r.Error)" }
            }
            foreach ($w in @(@('media', "$A", 'pause'), @('media', "$A", 'play'), @('media', "$A", 'seek', '1:30'))) {
                $r = Invoke-Cli $w
                if ($r.Code -ne 4) { return "$($w -join ' ') with no video: exit $($r.Code)" }
            }
            $true
        }
        Check 'virtual screens: a letter, a picture of their own size, and the show they follow' {
            $v = @((Get-State).virtual_screens)
            if (($v | ForEach-Object { $_.letter }) -join '' -ne 'AB') { return "letters $(($v | ForEach-Object { $_.letter }) -join ',')" }
            $missing = @('id', 'name', 'orientation', 'resolution', 'fit', 'follows', 'blackout') | Where-Object { -not $v[1].PSObject.Properties[$_] }
            if ($missing) { return "missing: $($missing -join ', ')" }
            if ($v[1].resolution -ne '1080p' -or $v[1].fit -ne 'fit' -or $v[1].orientation -ne 'landscape') { return "$($v[1].resolution), $($v[1].fit), $($v[1].orientation)" }
            $true
        }
        Check 'a virtual screen by its letter (either case) or id is the display it follows' {
            $of = (Get-State).virtual_screens[1].follows
            $r = Invoke-Cli @('timer', 'B', '5')
            if ($r.Code -ne 0) { return "timer B 5: exit $($r.Code): $($r.Error)" }
            $st = Get-State
            $s = $st.screens | Where-Object { $_.id -eq $of }
            if ($s.clock.mode.secs -ne 300) { return "the display it follows has $($s.clock.mode.secs) s" }
            if ($st.virtual_screens[1].clock.mode.secs -ne 300) { return 'B does not tell the same clock' }
            Invoke-Cli @('blackout', 'b', 'on') | Out-Null
            $on = (Get-State).virtual_screens[1].blackout
            Invoke-Cli @('blackout', 'V2', 'off') | Out-Null
            if (-not $on) { return 'b on: not black' }
            if ((Get-State).virtual_screens[1].blackout) { 'V2 off: still black' } else { $true }
        }
        Check 'a letter with no virtual screen is not found (exit 3), and named as typed' {
            $r = Invoke-Cli @('timer', 'P', '5')
            if ($r.Code -eq 3 -and $r.Error -match 'no display P') { $true } else { "exit $($r.Code): $($r.Error)" }
        }
        Check 'a screenshot of a virtual screen; one of all, or not a .png, is refused (exit 4)' {
            $file = Join-Path $Out 'screen-B-virtual.png'
            $r = Invoke-Cli @('screenshot', 'B', $file)
            if ($r.Code -ne 0 -or -not (Test-Path $file)) { return "exit $($r.Code): $($r.Error)" }
            $all = (Invoke-Cli @('screenshot', 'all', (Join-Path $Out 'all.png'))).Code
            $jpg = (Invoke-Cli @('screenshot', "$A", (Join-Path $Out 'one.jpg'))).Code
            if ($all -eq 4 -and $jpg -eq 4) { $true } else { "all: exit $all, jpg: exit $jpg" }
        }
        Check 'the Show panel''s focus: to a section, on, off; Live and Preview by it' {
            $r = Invoke-Cli @('focus', "$A", 'timer')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            $p = (Get-State).show_panel
            if (-not $p -or $p.section -ne 'timer') { return "the focus is on '$($p.section)'" }
            Invoke-Cli @('live', 'focused', 'off') | Out-Null
            $s = Get-Screen (Get-State) ([int]$p.display)
            if (@($s.preview) -notcontains 'timer') { return 'live focused off: the timer is not in Preview' }
            Invoke-Cli @('live', 'focused', 'on') | Out-Null
            Invoke-Cli @('focus', 'next') | Out-Null
            $next = (Get-State).show_panel.section
            if (-not $next -or $next -eq 'timer') { return "next: the focus is on '$next'" }
            Invoke-Cli @('focus', 'off') | Out-Null
            if ((Get-State).show_panel.section) { return 'off: still on a section' }
            $r = Invoke-Cli @('clear', 'focused')
            if ($r.Code -eq 3) { $true } else { "clear focused with no focus: exit $($r.Code)" }
        }
        Check 'setting maximize_across off, then on; a wrong value is refused (exit 4)' {
            foreach ($to in 'off', 'on') {
                Invoke-Cli @('setting', 'maximize_across', $to) | Out-Null
                $now = (Invoke-Cli @('setting', 'maximize_across')).Json.data.maximize_across
                if ($now -ne ($to -eq 'on')) { return "${to}: reads $now" }
            }
            $r = Invoke-Cli @('setting', 'fade_ms', '7')
            if ($r.Code -eq 4) { $true } else { "fade_ms 7: exit $($r.Code)" }
        }
        Check 'brightness and contrast: taken where DDC/CI answers, refused elsewhere (exit 4)' {
            foreach ($w in @(@('brightness', '1', '40'), @('contrast', '1', '70%'))) {
                $r = Invoke-Cli $w
                if ($r.Code -ne 0) { return "$($w -join ' '): exit $($r.Code): $($r.Error)" }
            }
            $r = Invoke-Cli @('brightness', '2', '40')
            if ($r.Code -eq 4) { $true } else { "the projector: exit $($r.Code)" }
        }
        Check 'volume, mute, cue, identify and window are taken' {
            foreach ($w in @(@('volume', '30'), @('mute', 'on'), @('mute', 'off'), @('cue', 'heads-up', 'off'), @('cue', 'heads-up', 'on'), @('cue', 'times-up', 'on'), @('cue', 'fade-out', 'off'), @('identify', 'on'), @('identify', 'off'))) {
                $r = Invoke-Cli $w
                if ($r.Code -ne 0) { return "$($w -join ' '): exit $($r.Code): $($r.Error)" }
            }
            $r = Invoke-Cli @('window', 'hide')
            if ($r.Code -eq 4) { $true } else { "window hide with no tray icon: exit $($r.Code)" }
        }
        Check 'a disconnected display''s windows go to the main one, and back with it' {
            # Tries for 10 s: they wait for the disconnect delay.
            $until = { param($what) foreach ($i in 1..20) { $s = @((Get-State).screens); if (& $what $s) { return $true }; Start-Sleep -Milliseconds 500 }; $false }
            $was = @((Get-State).screens)
            $on1 = ($was | Where-Object { $_.number -eq 1 }).windows
            $on2 = ($was | Where-Object { $_.number -eq 2 }).windows
            if (-not $on1 -or -not $on2) { return "$on1 windows on 1, $on2 on 2" }
            $r = Invoke-Cli @('demo-display', '2', 'off')
            if ($r.Code -ne 0) { return "off: exit $($r.Code): $($r.Error)" }
            $left = & $until { param($s) -not ($s | Where-Object { $_.number -eq 2 }) -and ($s | Where-Object { $_.number -eq 1 }).windows -eq $on1 + $on2 }
            $r = Invoke-Cli @('demo-display', '2', 'on')
            if ($r.Code -ne 0) { return "on: exit $($r.Code): $($r.Error)" }
            if (-not $left) { return 'its windows did not go to display 1' }
            $back = & $until { param($s) ($s | Where-Object { $_.number -eq 1 }).windows -eq $on1 -and ($s | Where-Object { $_.number -eq 2 }).windows -eq $on2 }
            if ($back) { $true } else { 'they did not come back with it' }
        }
        Check 'the window is as large after the widget as before it' {
            $was = Get-AppSize $AppProcess
            $r = Invoke-Cli @('window', 'widget')
            if ($r.Code -ne 0) { return "widget: exit $($r.Code): $($r.Error)" }
            Start-Sleep -Seconds 2
            $widget = Get-AppSize $AppProcess
            $r = Invoke-Cli @('window', 'show')
            if ($r.Code -ne 0) { return "show: exit $($r.Code): $($r.Error)" }
            Start-Sleep -Seconds 2
            $now = Get-AppSize $AppProcess
            if (-not $was -or -not $widget -or -not $now) { return 'its window was not found' }
            if ($widget.W -eq $was.W -and $widget.H -eq $was.H) { return 'the widget is as large as the window' }
            if ([math]::Abs($now.W - $was.W) -le 2 -and [math]::Abs($now.H - $was.H) -le 2) { $true } else { "$($was.W) x $($was.H) before, $($now.W) x $($now.H) after" }
        }
        Check 'profile load finds the demo''s setup whatever its capitals; reset queue empties the Queue' {
            $r = Invoke-Cli @('profile', 'load', 'HALL')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            Invoke-Cli @('reset', 'queue') | Out-Null
            $n = (Get-State).queued
            if ($n -eq 0) { $true } else { "$n change(s) still queued" }
        }
        # Last of these: every display takes this one's sections, the speaker's timer gone.
        Check "sync settings $A on: every display takes its pattern; off: each keeps it" {
            Invoke-Cli @('pattern', "$A", 'gray') | Out-Null
            Invoke-Cli @('sync', 'settings', "$A", 'on') | Out-Null
            $st = Get-State
            Invoke-Cli @('sync', 'settings', "$A", 'off') | Out-Null
            $off = Get-State
            Invoke-Cli @('pattern', 'all', 'none') | Out-Null
            if (-not $st.sync_screens) { return 'sync_screens is off' }
            $other = @($st.screens | Where-Object { $_.pattern -ne 'gray' })
            if ($other.Count -gt 0) { return "screen $($other[0].number) shows '$($other[0].pattern)'" }
            if ($off.sync_screens) { 'still on' } else { $true }
        }
    }

    Check 'cameras answers with a list (maybe empty)' {
        $r = Invoke-Cli @('cameras')
        if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
        if ($null -eq $r.Json.data.PSObject.Properties['cameras']) { return 'no cameras field' }
        $true
    }
    Check 'a camera that is not there is not found (exit 3)' {
        $r = Invoke-Cli @('media', "$A", 'camera', 'no such camera here')
        if ($r.Code -eq 3) { $true } else { "exit $($r.Code)" }
    }

    # The sounds and patterns folders: beside seraphim.exe (the demo: in its own
    # temporary folder; a folder that can't be written to: in the data folder).
    # The shipped assets\sounds and assets\patterns: beside the exe, or the demo's copy.
    $roots = @()
    if ($Demo -and $Started) { $roots += @(Get-DemoDir $Started.Id) }
    if ($BinDir) { $roots += $BinDir }
    $root = $roots | Where-Object { Test-Path (Join-Path $_ 'assets\sounds') } | Select-Object -First 1
    Check 'the sounds folder has the shipped sounds' {
        if (-not $root) { return "no assets\sounds folder in: $($roots -join ', ')" }
        $missing = @('01_ding.wav', '02_bells.wav', '03_announcement.wav') | Where-Object { -not (Test-Path (Join-Path $root "assets\sounds\$_")) }
        if ($missing) { "missing $($missing -join ', ')" } else { $true }
    }
    Check 'the patterns folder has the shipped pattern files' {
        if (-not $root) { return 'no folder found' }
        $missing = @('01_grid.svg', '02_color-bars.svg', '03_white.svg', '04_black.svg', '05_gray-50.svg') | Where-Object { -not (Test-Path (Join-Path $root "assets\patterns\$_")) }
        if ($missing) { "missing $($missing -join ', ')" } else { $true }
    }

    # Audience marks (demo only: on real screens that's someone's show setup).
    if ($Demo) {
        Check "audience $B on, then toggled off" {
            Invoke-Cli @('audience', "$B", 'on') | Out-Null
            if (-not (Get-Screen (Get-State) $B).audience) { return 'not marked' }
            Invoke-Cli @('audience', "$B", 'toggle') | Out-Null
            if ((Get-Screen (Get-State) $B).audience) { return 'still marked' }
            $true
        }
    }

    # Timers. A countdown or message already on the screen can't be put back as it was
    # (where it had got to), so its timer checks are left out.
    if ((Get-Screen $Before $A).clock -or (Get-Screen $Before $A).message -or $AHeld) {
        Skip "timers on $A" "screen $A has a countdown or message of its own, or something waiting in Next; clear it in the Show panel to run them"
    } else {
        Check "countdown of 15 minutes on $A runs" {
            $r = Invoke-Cli @('timer', "$A", 'start', '15m')
            if ($r.Code -ne 0) { return "exit $($r.Code)" }
            $c = (Get-Screen (Get-State) $A).clock
            if (-not $c) { return 'no clock' }
            if ($c.mode.kind -ne 'minutes' -or -not $c.running) { return "mode $($c.mode.kind), running $($c.running)" }
            $first = $c.digits
            Start-Sleep -Seconds $TickWaitSec
            $later = (Get-Screen (Get-State) $A).clock.digits
            if ($later -ne $first) { $true } else { "still $first after $TickWaitSec s" }
        }
        $shot = Save-ScreenShot $A 'countdown'
        Check "screen $A shows the countdown (not black)" { if (-not (Test-AllBlack $shot)) { $true } else { 'all black' } } $shot
        Check 'pause stops it' {
            Invoke-Cli @('timer', "$A", 'pause') | Out-Null
            if ((Get-Screen (Get-State) $A).clock.running) { 'still running' } else { $true }
        }
        $shot = Save-ScreenShot $A 'countdown-paused'
        Check 'a paused countdown is yellow (digits and PAUSED)' {
            if (-not $shot) { return 'no screenshot' }
            $n = [SeraphimTestWin32]::CountNear($shot, 0xf1, 0xc2, 0x1b, 24)
            if ($n -gt 100) { $true } else { "$n yellow pixels" }
        } $shot
        Check 'reset puts it back to 15:00' {
            Invoke-Cli @('timer', "$A", 'reset') | Out-Null
            $c = (Get-Screen (Get-State) $A).clock
            if ($c.digits -eq '15:00' -and -not $c.running) { $true } else { "$($c.digits), running $($c.running)" }
        }
        Check 'a message shows with it' {
            Invoke-Cli @('timer', "$A", 'message', 'Q&A next') | Out-Null
            $m = (Get-Screen (Get-State) $A).message
            if ($m -eq 'Q&A next') { $true } else { "message is '$m'" }
        }
        $null = Save-ScreenShot $A 'countdown-message'
        Check 'a countdown to 18:30, then the clock' {
            Invoke-Cli @('timer', "$A", 'to', '18:30') | Out-Null
            if ((Get-Screen (Get-State) $A).clock.mode.kind -ne 'until') { return 'not until' }
            Invoke-Cli @('timer', "$A", 'clock') | Out-Null
            if ((Get-Screen (Get-State) $A).clock.mode.kind -eq 'clock') { $true } else { 'not the clock' }
        }
        $null = Save-ScreenShot $A 'clock'
        Check 'short forms: 15 is a countdown, 18:30 counts to a time' {
            Invoke-Cli @('timer', "$A", '15') | Out-Null
            if ((Get-Screen (Get-State) $A).clock.mode.kind -ne 'minutes') { return 'not minutes' }
            Invoke-Cli @('timer', "$A", '18:30') | Out-Null
            if ((Get-Screen (Get-State) $A).clock.mode.kind -eq 'until') { $true } else { 'not until' }
        }
        Check 'a stopwatch (0) counts up and takes laps' {
            Invoke-Cli @('timer', "$A", '0') | Out-Null
            $c = (Get-Screen (Get-State) $A).clock
            if ($c.mode.kind -ne 'stopwatch' -or -not $c.running) { return "mode $($c.mode.kind), running $($c.running)" }
            Start-Sleep -Seconds $TickWaitSec
            Invoke-Cli @('timer', "$A", 'lap') | Out-Null
            Start-Sleep -Seconds $TickWaitSec
            Invoke-Cli @('timer', "$A", 'lap') | Out-Null
            $laps = @((Get-Screen (Get-State) $A).clock.laps)
            if ($laps.Count -ne 2) { return "$($laps.Count) laps" }
            if ($laps | Where-Object { $_ -notmatch '^\d+:\d\d$' }) { return "laps $($laps -join ' / ')" }
            $true
        }
        $shot = Save-ScreenShot $A 'stopwatch-laps'
        Check "screen $A shows the stopwatch and its laps (not black)" { if (-not (Test-AllBlack $shot)) { $true } else { 'all black' } } $shot
        Check 'reset takes the laps away' {
            Invoke-Cli @('timer', "$A", 'reset') | Out-Null
            $c = (Get-Screen (Get-State) $A).clock
            if (@($c.laps).Count -eq 0 -and $c.digits -eq '00:00') { $true } else { "$($c.digits), $(@($c.laps).Count) laps" }
        }
        Check 'lap with no clock on the screen is refused (exit 3)' {
            Invoke-Cli @('timer', "$A", 'off') | Out-Null
            $r = Invoke-Cli @('timer', "$A", 'lap')
            Invoke-Cli @('timer', "$A", 'clock') | Out-Null
            if ($r.Code -eq 3) { $true } else { "exit $($r.Code)" }
        }
        Check 'typed lengths: 7m30 is seven and a half minutes' {
            Invoke-Cli @('timer', "$A", '7m30') | Out-Null
            $c = (Get-Screen (Get-State) $A).clock
            if ($c.mode.kind -ne 'minutes') { return "mode $($c.mode.kind)" }
            # It starts at once, so the digits may already read 7:29: the length is what was typed.
            if ($c.mode.secs -eq 450) { $true } else { "a length of $($c.mode.secs) s, showing $($c.digits)" }
        }
        Check 'start 2m runs at once; pause and start again' {
            Invoke-Cli @('timer', "$A", 'start', '2m') | Out-Null
            if (-not (Get-Screen (Get-State) $A).clock.running) { return 'not running' }
            Invoke-Cli @('timer', "$A", 'pause') | Out-Null
            if ((Get-Screen (Get-State) $A).clock.running) { return 'still running after pause' }
            Invoke-Cli @('timer', "$A", 'pause') | Out-Null
            if ((Get-Screen (Get-State) $A).clock.running) { $true } else { 'pause again did not restart it' }
        }
        Check 'stopwatch (the word) starts a stopwatch' {
            Invoke-Cli @('timer', "$A", 'stopwatch') | Out-Null
            $kind = (Get-Screen (Get-State) $A).clock.mode.kind
            if ($kind -eq 'stopwatch') { $true } else { "mode $kind" }
        }
        Check 'a timer that makes no sense is a usage error (exit 2)' {
            $r = Invoke-Cli @('timer', "$A", 'soon')
            if ($r.Code -eq 2) { $true } else { "exit $($r.Code)" }
        }
        Check "timer off on $A" {
            Invoke-Cli @('timer', "$A", 'off') | Out-Null
            if (-not (Get-Screen (Get-State) $A).clock) { $true } else { 'clock still there' }
        }
        $shot = Save-ScreenShot $A 'message-alone'
        Check 'the message stays without the timer, centered' {
            if ((Get-Screen (Get-State) $A).message -ne 'Q&A next') { return 'message gone' }
            if (Test-AllBlack $shot) { 'all black' } else { $true }
        } $shot
        Check 'an empty message takes it away' {
            Invoke-Cli @('timer', "$A", 'message') | Out-Null
            if (-not (Get-Screen (Get-State) $A).message) { $true } else { 'message still there' }
        }
    }
    if ($Demo) { $null = Save-AppShot $AppProcess '02-after-timers' }

    # The soundboard and the waiting music, from the CLI. They play aloud for a few
    # seconds. On real screens, left out while something of the user's already plays.
    $soundsBefore = if ($Before.PSObject.Properties['sounds']) { $Before.sounds.playing } else { $null }
    $musicBefore = $Before.PSObject.Properties['music'] -and $Before.music.playing
    if (-not $Demo -and ($soundsBefore -or $musicBefore)) {
        Skip 'the soundboard and the waiting music' 'something already plays on the soundboard; stop it to run them'
    } else {
        Write-Host 'Playing the announcement and the waiting music for a few seconds.'
        Check 'sound 3 (the announcement) plays; sound 3 stop fades it out' {
            $r = Invoke-Cli @('sound', '3')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            Start-Sleep -Milliseconds 400
            $now = (Get-State).sounds.playing
            if ($now -ne 3) { return "playing '$now' (is a sound device connected?)" }
            Invoke-Cli @('sound', '3', 'stop') | Out-Null
            Start-Sleep -Seconds 2
            $now = (Get-State).sounds.playing
            if ($null -eq $now) { $true } else { "still playing $now" }
        }
        Check 'sound 1 loop on is refused: built-in sounds do not loop (exit 4)' {
            $r = Invoke-Cli @('sound', '1', 'loop', 'on')
            if ($r.Code -ne 4) { return "exit $($r.Code)" }
            if (@((Get-State).sounds.looping) -contains 1) { 'looping anyway' } else { $true }
        }
        Check 'sound 50 (an empty button) is not found (exit 3)' {
            $r = Invoke-Cli @('sound', '50')
            if ($r.Code -eq 3) { $true } else { "exit $($r.Code)" }
        }
        Check 'sound 0 play: the waiting music plays, with its piece' {
            Invoke-Cli @('sound', '0', 'play') | Out-Null
            Start-Sleep -Milliseconds 500
            $m = (Get-State).music
            if (-not $m.playing) { return 'not playing (is a sound device connected?)' }
            if ($null -eq $m.seed) { 'no seed' } else { $true }
        }
        # On real screens a new piece would replace the one the user keeps.
        if ($Demo) {
            Check 'sound 0 shuffle: a new piece, still playing' {
                $was = (Get-State).music.seed
                Invoke-Cli @('sound', '0', 'shuffle') | Out-Null
                Start-Sleep -Milliseconds 300
                $m = (Get-State).music
                if (-not $m.playing) { return 'stopped' }
                if ($m.seed -eq $was) { 'the same piece' } else { $true }
            }
        }
        Check 'sound 0 toggles it off, then on with the same piece' {
            $was = (Get-State).music.seed
            Invoke-Cli @('sound', '0') | Out-Null
            if ((Get-State).music.playing) { return 'still playing after a toggle' }
            Start-Sleep -Milliseconds 500
            Invoke-Cli @('sound', '0') | Out-Null
            Start-Sleep -Milliseconds 300
            $m = (Get-State).music
            if (-not $m.playing) { return 'not playing after a second toggle' }
            if ($m.seed -ne $was) { "piece $($m.seed), was $was" } else { $true }
        }
        Check 'a sound while the music plays: both, then sound stop all stops both' {
            Invoke-Cli @('sound', '1') | Out-Null
            Start-Sleep -Milliseconds 200
            $st = Get-State
            if (-not $st.music.playing) { return 'the music stopped for the sound (it should only duck)' }
            Invoke-Cli @('sound', 'stop', 'all') | Out-Null
            $st = Get-State
            if ($st.music.playing) { 'the music still plays' } else { $true }
        }
        Check 'sound 0 stop after stop all is fine (exit 0)' {
            $r = Invoke-Cli @('sound', '0', 'stop')
            if ($r.Code -eq 0) { $true } else { "exit $($r.Code)" }
        }
    }

    # Refusals.
    Check 'an unknown monitor is not found (exit 3)' {
        $r = Invoke-Cli @('blackout', '99', 'on')
        if ($r.Code -eq 3) { $true } else { "exit $($r.Code)" }
    }
    Check 'an unknown profile is not found (exit 3)' {
        $r = Invoke-Cli @('profile', 'load', 'no such profile here')
        if ($r.Code -eq 3) { $true } else { "exit $($r.Code)" }
    }
    Check 'an unknown command is a usage error (exit 2)' {
        $r = Invoke-Cli @('dance')
        if ($r.Code -eq 2) { $true } else { "exit $($r.Code)" }
    }
    Check 'a screenshot never replaces a file (exit 4)' {
        # A stand-in file for the screenshot to refuse; removed after, so it isn't in the zip.
        $file = Join-Path $Out 'already-here.png'
        Set-Content -Path $file -Value 'x'
        try {
            $r = Invoke-Cli @('screenshot', "$A", $file)
            $kept = (Get-Content $file -Raw).Trim() -eq 'x'
        } finally {
            Remove-Item -LiteralPath $file -ErrorAction SilentlyContinue
        }
        if ($r.Code -eq 4 -and $kept) { $true } else { "exit $($r.Code), kept $kept" }
    }
    Check 'a screenshot with --replace replaces a file' {
        # The same stand-in, replaced this time by a real PNG; removed after.
        $file = Join-Path $Out 'replace-me.png'
        Set-Content -Path $file -Value 'x'
        try {
            $r = Invoke-Cli @('screenshot', "$A", $file, '--replace')
            $bytes = [System.IO.File]::ReadAllBytes($file)
            # Every PNG starts with these 8 bytes (its signature).
            $png = $bytes.Length -gt 8 -and $bytes[0] -eq 0x89 -and $bytes[1] -eq 0x50 -and $bytes[2] -eq 0x4E -and $bytes[3] -eq 0x47
            $left = @(Get-ChildItem -LiteralPath $Out -Filter 'replace-me.png*').Count
        } finally {
            Remove-Item -LiteralPath $file -ErrorAction SilentlyContinue
        }
        if ($r.Code -eq 0 -and $png -and $left -eq 1) { $true } else { "exit $($r.Code), png $png, files $left" }
    }
    # A camera by name, last: after every screenshot (screens and Seraphim's own window),
    # so no picture from the camera can end up in the zip. Demo only (the demo's media is
    # its own, not the user's); the first camera Windows has goes Live on screen A for a
    # moment (its light comes on), then off. This check takes no screenshot.
    if ($Demo) {
        # Each of the four media places: Live when it holds something, not found (exit 3)
        # when it's empty. Demo only: it picks the media, which a real run would change.
        Check "media $A 1 to 4: Live when filled, not found when empty" {
            try {
                foreach ($n in 1..4) {
                    $r = Invoke-Cli @('media', "$A", "$n")
                    if ($r.Code -eq 0) {
                        if (-not (Get-Screen (Get-State) $A).media) { return "place ${n}: screen $A shows no media" }
                    } elseif ($r.Code -ne 3) {
                        return "place ${n}: exit $($r.Code): $($r.Error)"
                    }
                }
            } finally {
                Invoke-Cli @('media', "$A", 'off') | Out-Null
            }
            if (-not (Get-Screen (Get-State) $A).media) { $true } else { 'still on the screen' }
        }
        $cams = @((Invoke-Cli @('cameras')).Json.data.cameras)
        if ($cams.Count -gt 0 -and $cams[0]) {
            $cam = $cams[0].name
            Check "media $A camera (the first camera), then off" {
                try {
                    # With one camera, no name is needed; with several, the first by name.
                    $words = if ($cams.Count -eq 1) { @('media', "$A", 'camera') } else { @('media', "$A", 'camera', $cam) }
                    $r = Invoke-Cli $words
                    if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
                    Start-Sleep -Milliseconds 500
                    $st = Get-State
                    $screen = Get-Screen $st $A
                    if (-not $screen.media) { return "screen $A shows no media" }
                    if ($screen.media_info.camera -ne $cam) { return "screen $A media_info.camera is '$($screen.media_info.camera)'" }
                    $listed = @((Invoke-Cli @('cameras')).Json.data.cameras | Where-Object { $_.in_use })
                    if ($listed.Count -ne 1 -or $listed[0].name -ne $cam) { return 'cameras does not mark it in use' }
                } finally {
                    # Off the screen whatever happened above.
                    Invoke-Cli @('media', "$A", 'off') | Out-Null
                }
                if (-not (Get-Screen (Get-State) $A).media) { $true } else { 'still on the screen' }
            }
        } else {
            Skip "media $A camera (the first camera), then off" 'no camera on this PC'
        }
    }
} catch {
    # Something outside a check went wrong: noted, and the run carries on to its report.
    $Results.Add([pscustomobject]@{ Name = 'the checks ran to the end'; Ok = $false; Skipped = $false; Why = $_.Exception.Message; Shot = $null })
    Write-Host "[FAIL] the checks ran to the end - $($_.Exception.Message)"
} finally {
    Restore-Screens
    $After = Get-State
    if ($After) { $After | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $Out 'state-after.json') }
}

# Everything touched is back as it was (real mode: the whole point).
Check 'every screen touched is back as it was' {
    if (-not $After) { return 'no state after' }
    foreach ($n in ($A, $B | Select-Object -Unique)) {
        $was = Get-Screen $Before $n
        $now = Get-Screen $After $n
        foreach ($f in 'blackout', 'pattern', 'audience', 'media', 'mask', 'message') {
            if ("$($was.$f)" -ne "$($now.$f)") { return "screen $n $f was '$($was.$f)', is '$($now.$f)'" }
        }
        if ([bool]$was.clock -ne [bool]$now.clock) { return "screen $n clock differs" }
        $heldWas = (@(& $heldOf $was) | Sort-Object) -join ','
        $heldNow = (@(& $heldOf $now) | Sort-Object) -join ','
        if ($heldWas -ne $heldNow) { return "screen $n waiting in Next was '$heldWas', is '$heldNow'" }
        $switchWas = (@(& $previewOf $was) | Sort-Object) -join ','
        $switchNow = (@(& $previewOf $now) | Sort-Object) -join ','
        if ($switchWas -ne $switchNow) { return "screen $n sections in Next were '$switchWas', are '$switchNow'" }
    }
    $true
}
}

# Demo: close it, then let the app save its own views (it walks them and quits).
if ($Demo -and $Started) {
    if ($CanRun) {
        Check 'restart: this copy quits and a new one answers' {
            $r = Invoke-Cli @('restart')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            if (-not $Started.WaitForExit(15000)) { return 'still running after 15 s' }
            # The new copy: from this folder, started during this run.
            $new = $null
            $until = (Get-Date).AddSeconds($StartTimeoutSec)
            while (-not $new -and (Get-Date) -lt $until) {
                $new = Get-Process -Name 'seraphim' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $App -and $_.StartTime -ge $RunStart } | Select-Object -First 1
                if (-not $new) { Start-Sleep -Milliseconds 200 }
            }
            if (-not $new) { return 'no new copy' }
            $script:Started = $new
            $DemoPids.Add($new.Id)
            if (Wait-ForApp) { $true } else { 'the new copy does not answer' }
        }
        Check 'quit: it quits, and nothing starts it again but a new start' {
            $r = Invoke-Cli @('quit')
            if ($r.Code -ne 0) { return "exit $($r.Code): $($r.Error)" }
            if (-not $Started.WaitForExit(15000)) { return 'still running after 15 s' }
            # The demo's CLI starts nothing, with --start neither.
            $state = (Invoke-Cli @('state')).Code
            $panic = (Invoke-Cli @('panic', 'on', '--start')).Code
            if ($state -eq 3 -and $panic -eq 3) { $true } else { "exit $state, $panic after it quit" }
        }
    }
    Stop-Process -Id $Started.Id -ErrorAction SilentlyContinue
    $views = Join-Path $Out 'views'
    $walk = Start-Process -FilePath $App -ArgumentList '--screenshots', "`"$views`"" -PassThru -Wait
    $DemoPids.Add($walk.Id)
    Check 'the app saves a screenshot of each view' {
        $pngs = @(Get-ChildItem -Path $views -Filter '*.png' -ErrorAction SilentlyContinue)
        if ($walk.ExitCode -eq 0 -and $pngs.Count -gt 0) { $true } else { "exit $($walk.ExitCode), $($pngs.Count) PNGs" }
    }
}

# Real: a Seraphim this run started is stopped again (its close button may only send it
# to the widget); one that was already running is left alone.
if (-not $Demo -and $Started) {
    Stop-Process -Id $Started.Id -ErrorAction SilentlyContinue
}

# Seraphim 0.4 writes its data as TOML (seraphim.conf.toml, seraphim.keys.toml,
# seraphim.show.toml, seraphim.history.toml, profiles\*.toml). A file written during this
# run in the old forms (seraphim.conf, show.json, history.json, profiles\*.json) fails.
# Demo: each demo app's temporary folder. Real: the data folder (portable or %APPDATA%).
$dataDirs = @()
if ($Demo) {
    foreach ($id in $DemoPids) { $dataDirs += @(Get-DemoDir $id) }
} elseif ($BinDir -and (Test-Path (Join-Path $BinDir 'portable'))) {
    $dataDirs += Join-Path $BinDir 'data'
} else {
    $dataDirs += Join-Path $env:APPDATA 'Seraphim'
}
Check 'data files are written as TOML' {
    $old = @()
    foreach ($dir in $dataDirs | Where-Object { Test-Path $_ }) {
        foreach ($sub in @($dir, (Join-Path $dir 'profiles'))) {
            if (-not (Test-Path $sub)) { continue }
            $new = @(Get-ChildItem -Path $sub -File | Where-Object { $_.LastWriteTime -ge $RunStart.AddMinutes(-1) })
            $old += @($new | Where-Object { $_.Name -in @('seraphim.conf', 'show.json', 'history.json') -or ($sub -like '*profiles' -and $_.Extension -eq '.json') } | ForEach-Object { $_.Name })
        }
    }
    if ($old.Count -gt 0) { "old-format files written: $($old -join ', ')" } else { $true }
}

# --- Seraphim's own logs ----------------------------------------------------------------

# Copies the app's log files from this run into app-logs\. Demo: each demo app's
# temporary folder. Real: the portable data folder or %LOCALAPPDATA%\Seraphim\logs, only
# files written since the run started (personal data is kept out of them by the app).
$AppLogs = Join-Path $Out 'app-logs'
New-Item -ItemType Directory -Force -Path $AppLogs | Out-Null
$logSources = @()
if ($Demo) {
    foreach ($id in $DemoPids) {
        foreach ($dir in Get-DemoDir $id) {
            $logSources += [pscustomobject]@{ Name = "demo-$id"; Dir = (Join-Path $dir 'logs'); All = $true }
        }
    }
} else {
    $dir = if ($BinDir -and (Test-Path (Join-Path $BinDir 'portable'))) { Join-Path $BinDir 'data\logs' } else { Join-Path $env:LOCALAPPDATA 'Seraphim\logs' }
    $logSources += [pscustomobject]@{ Name = 'seraphim'; Dir = $dir; All = $false }
}
$copiedLogs = 0
foreach ($src in $logSources) {
    if (-not (Test-Path $src.Dir)) { continue }
    $dest = Join-Path $AppLogs $src.Name
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    Get-ChildItem -Path $src.Dir -File | Where-Object { $src.All -or $_.LastWriteTime -ge $RunStart.AddMinutes(-1) } | ForEach-Object {
        Copy-Item $_.FullName $dest
        $copiedLogs++
    }
}

# --- The report -------------------------------------------------------------------------

$failed = @($Results | Where-Object { -not $_.Ok -and -not $_.Skipped })
$skipped = @($Results | Where-Object { $_.Skipped })
$md = New-Object System.Text.StringBuilder
[void]$md.AppendLine("# Seraphim test ($Mode)")
[void]$md.AppendLine('')
# A middle dot made from its code: Windows PowerShell 5.1 reads a script without a BOM as
# ANSI, so non-ASCII text in this file would come out garbled. Keep the file ASCII.
$dot = [char]0xB7
[void]$md.AppendLine(("{0} $dot {1} $dot {2} of {3} checks passed, {4} skipped" -f (Get-Date -Format 'yyyy-MM-dd HH:mm'), $BinDir, ($Results.Count - $failed.Count - $skipped.Count), ($Results.Count - $skipped.Count), $skipped.Count))
[void]$md.AppendLine('')
[void]$md.AppendLine('| | Check | Note | Screenshot |')
[void]$md.AppendLine('| --- | --- | --- | --- |')
foreach ($r in $Results) {
    $mark = if ($r.Ok) { 'pass' } elseif ($r.Skipped) { 'skipped' } else { '**FAIL**' }
    $shot = if ($r.Shot) { "[$(Split-Path $r.Shot -Leaf)]($(Split-Path $r.Shot -Leaf))" } else { '' }
    [void]$md.AppendLine("| $mark | $($r.Name) | $($r.Why -replace '\|', '/') | $shot |")
}
[void]$md.AppendLine('')
[void]$md.AppendLine('## Look at these')
[void]$md.AppendLine('')
[void]$md.AppendLine('Screenshots of the screens (`screen-*.png`): the grid lines are 1 px and even, the color bars are in order, the countdown and its message are centered and readable. Seraphim''s own window (`app-*.png`, and `views\` in demo mode): nothing cut off or overlapping.')
[void]$md.AppendLine('')
[void]$md.AppendLine('## Checks by eye (not automated)')
[void]$md.AppendLine('')
foreach ($item in @(
    'Crossfades between patterns and pictures look smooth over the Fade Time.',
    'Video plays (mpv and Windows), loops, pauses with Space; a clock shows over it.',
    'The soundboard: each sound plays once, crossfades, at the chosen volume.',
    'Generative Chiptune (button 0, real mode): a click starts it (fading in), another fades it out; it plays the same piece again; hold it half a second, or Shift+click, for a new piece (the seed in its tip changes). It goes quieter while another sound plays.',
    'Loop by hand: hold one of your own sound buttons half a second, or Shift+click it: the loop circle appears and it does not play; again, the circle goes. A quick click still plays.',
    'Blackout and pattern fades on a projector; nothing shows in a screen recording.',
    'Real monitors at 100 %, 125 % and 150 % scaling: tiles, previews and the canvas dot grid.',
    'Find My Mouse, the volume keys, and global shortcuts while another app is in front. The defaults: Ctrl+Shift+Alt+W widget, Ctrl+Shift+Alt+I identify, Ctrl+Shift+Alt+B panic, Ctrl+Shift+Alt+K blackout here; Find My Mouse is Ctrl twice.',
    'Settings: the sections read About, Application, Appearance, Previews, Canvas, Interactive, Show, Safety, Groups, Shortcuts, Mouse, Debug. Each heading''s Reset resets only what''s under it.',
    'Settings > Shortcuts: + adds a second and a third key to an action; click a key and press new ones to change it; x (on hover) removes one; the reset arrow puts the defaults back. The keys are in seraphim.keys.toml beside seraphim.conf.toml.',
    'Settings > Shortcuts: give an action keys another action has (say Ctrl+Shift+Alt+I). The reason shows in yellow under the action''s name, and the key box stays open with a yellow border; another key or Esc ends it. Switching section also ends it.',
    'Settings > Shortcuts: a global key another app holds has a yellow border and a warning sign, and the reason in yellow under the action''s name (no tooltip).',
    'Settings > About: Check for Updates Automatically and Update Channel (Stable, Pre-release) sit above Check for Updates. With Pre-release, a test build on GitHub is offered: Check for Updates becomes Update, with one "is available" left of it and the release page right of it. The version opens its release page on GitHub.',
    'Sounds play whole: after a quiet minute, the ding on a monitor''s speakers (or a USB or Bluetooth output) is heard from its first strike; at once again, whole.',
    'Snap Layouts: rest the pointer on Seraphim''s Maximize button. The layouts flyout opens, the button looks hovered, and a click still maximizes and restores. Try at 100 %, 150 % and 200 % scaling.',
    'Ctrl+K: the action search opens with the cursor in it; typing narrows the list, up and down pick, Enter runs the action, Esc closes. Try "bo 2", "grid" and a profile''s name.',
    'Floating Show panel, a countdown running on its screen: it does not flash. Its title shows the screen number in a box (like [1]), in white, not a colored emoji.',
    'Groups (real mode): save a group, change a monitor''s brightness in the Inspector, then load the group. The brightness and contrast go back to what was saved.',
    'Tab moves through the controls in a sensible order with an accent ring round the focused one; Space and Enter press it. Write down the order if it jumps around.',
    'A countdown on a screen keeps counting, and rings its bells, while a file dialog (Choose..., Import...) is open.',
    'Floating Show panel (Pin it off the Inspector): no Windows title bar; drag it by its header (not by the screen menu or the buttons); its top and bottom edges resize it; x closes it; the taskbar shows its title. Docked, it has no Pin button.',
    'The Show panel looks centred: the same space left and right of its contents, the scrollbar included.',
    'The main window, the floating Show panel and the widget show no resize grip, but each still resizes from its edges and bottom-right corner.',
    'Settings > Debug: right-click the text for Copy and Select All; Copy with some text selected copies that, otherwise all of it. Copy in the Inspector copies too (paste it in Notepad).',
    'A video in a media place: its preview is sharp and not stretched (try a 16:9 and a 4:3 or portrait video).',
    'The ChArUco pattern: a chessboard with a marker in each white square and no text; on two extended screens the markers differ (OpenCV or a ChArUco app finds each screen''s board).',
    'The patterns list fills the panel width, four to a row, like the media tiles.',
    'Media rotation (R) works like the scale (S): drag it, type a number, double-click for 0. The scale has an S before it.',
    'Right-click a soundboard button: only your own sounds have a menu, with only Replace..., no wider than it needs.',
    'With nothing on a screen, the square above its tiles has no fill: it blends into the canvas and the Inspector.',
    'The walk-in music button has no circle around it.',
    'Playing sounds show levels: six thin bars, centred, a wave passing across them.',
    'The timer on a screen, its tile and the Show panel pictures: no red tint at the digits'' edges, and Next looks like Live.',
    'Find My Mouse (Ctrl twice, or a shake) shows a big arrow in your pointer''s colours (Settings > Accessibility > Mouse pointer; black edged in white if they can''t be read), while Seraphim itself is in front too; with Seraphim minimized, the arrow sits over the real pointer, its tip on the pointer''s spot. Shake Distance defaults to 2400 px and goes no lower than 1200.',
    'The logo at the top-left is as big as on the tile previews, with no gaps round its eyes; only its centre eye (and ring) turns red while something is Live on a screen.',
    'Show panel: with the mouse over a section, Ctrl+Enter puts it Live and Ctrl+Shift+Enter in Next; only that section''s Next | Live switch is outlined, the others colour only the label. Live has the dot-in-circle, Next no icon.',
    'Show panel: the lines between sections run from edge to edge, as the line under the header.',
    'Media: four places under the camera row; click an empty one and Choose... fills it; drag a place onto another to swap their order; Choose... shows the picked file''s name and size.',
    'Media: the mirror button after R mirrors left-right, then top-bottom, then back, on the screen and in the previews.',
    'Media: paste a long YouTube link; the field shows the site, ..., and the video''s code at the end.',
    'Patterns: Grid, ChArUco, Color Bars, Sync, Black, White, Gray, Noise, in that order, and no None tile.',
    'Noise on a screen moves like a television''s static and hisses quietly; a blackout over it (or the panic button) silences it, and it hisses again when lifted.',
    'Patterns: Sync and Noise have a small speaker before their names; the Noise tile moves, its dots as fine as the screen''s.',
    'Timer with nothing set: Start runs a 15-minute countdown at once (its tip says so); Page Up does the same.',
    'Show panel: each section''s Next half holds its label inside its border, a line divides it from Live, and the titles fit before Clear. The Live button under the pictures has a grey border, only its label red when Live.',
    'Identify on a primary audience monitor: the star sits inside the red ring, as above its tile on the canvas.',
    'With a single monitor, holding its mark (the star) on the canvas marks it for the audience; dragging it and letting it snap back adds no Undo step.',
    'Hide from Screen Captures is on in a fresh install. Show panel pictures: Next outlines Seraphim''s window (with its logo) and the floating panel, as the canvas does; Live fills their places and outlines them in white.',
    'A disconnected monitor of the profile: its nickname and model above its outline (no number); drag it in Pixels and it snaps beside the others; the Queue lists it as moved, and after Apply it is there when plugged back in. With one monitor left, dragging that one moves the disconnected ones. A monitor staged to move leaves a sparsely dotted outline reading MOVED (DISCONNECTED''s is dashed).',
    'Show panel with Next on, a screen showing a picture: put its Media in Next, click another of the four places: the screen keeps its picture, Next shows the new one; Live puts it on.',
    'Double-click seraphim-cli.exe in Explorer: the help shows and the window waits for Enter. From PowerShell, seraphim-cli alone prints the help and returns at once.',
    'seraphim-cli completions powershell | Out-String | Invoke-Expression, then seraphim-cli <Tab>: the commands; seraphim-cli blackout <Tab>: display numbers; seraphim-cli displys: did you mean displays?',
    'Show panel: click FTB and its fill turns to the Live colour over the Fade Time as the screen goes black, and back as it comes back; a double-click switches at once.',
    'A disconnected monitor has a dashed square where its number would be. Plug in or unplug a monitor: the Inspector and the Show panel stay on the monitor they showed, even if its number changes.',
    'The FPS button reads 05 FPS, not 5 FPS, and keeps its width as the measured rate changes; the widget''s too.',
    'Settings > About: Application Folder ("Where this instance is.") and Configuration Folder ("Settings and groups.") sit above Update Channel.',
    'Ctrl+K: Restart Seraphim saves and comes back (the show as it was); Check for Updates and Update and Restart are there in a release with update checks on. seraphim-cli restart does the same; seraphim-cli update check answers with current, latest and newer.',
    'Widget Transparent Until Hovered sits under Settings > Application, its tip "Requires a restart."; on (then restart): the widget shows the desktop through it, and the log has no "Transparent window was requested" warning.',
    'Inspector on a laptop screen: Output says Integrated and there is no Monitor Input row; Through says Graphics Card when straight to it.',
    'Media popups: the header row is the same height for a cue, a playlist and the waiting music (switch between buttons with the popup open).',
    'Settings tips are short, one line in most rows.',
    'Inspector: the nickname pencil and the search icon after the model sit level with the middle of their text.',
    'Manage Setups, a setup with many displays in a narrow window: the horizontal scroll bar sits under the last display row, not over it.',
    'Every text says setup, never profile or group: the bottom bar''s menu (Manage Setups...), Save''s and +''s tips, Settings > Setups, the Ctrl+K actions (Load Setup: ...).',
    'Layout: the soundboard is on the left with the panic button at its top; the Show panel opens docked beside it; its toggle is the canvas''s top-left corner; Identify (icon only) sits under the soundboard; History is left of Undo; the logo is centred over the soundboard.',
    'Disconnected monitors: a click on the outline selects it (accent outline) and the Inspector shows its saved details, nickname editable, with the take-out button where the number goes; the table lists it after the others, dimmed.',
    'DDC/CI (real mode, a monitor that answers): Inspector > Monitor hardware has Input and Power dropdowns; Off or another input asks first; On wakes it from Standby.',
    'A disconnected monitor''s dashed number square is empty; the status bar reads the missing monitor in yellow with a warning sign.',
    'Waiting music: pieces are at 90, 110, 120 or 124 BPM (the popup''s four words end with it).',
    'Settings > Shortcuts: each key cap is as tall as the + button, its keys and x (on hover) in its middle; the label, + and caps are level in their rows.',
    'A beta build''s fresh install shows the CPU and memory lines in the toolbar.',
    'Find My Mouse with Seraphim minimized: the big arrow covers the real pointer (no small arrow shows inside it); when it fades the pointer is back as it was, your own cursor scheme included.',
    'Widget: CPU and memory sit right after the frame-rate button; the take-out-of-profile button over a disconnected monitor has no background, hovered or not.',
    'A disconnected monitor: its eye and Show square sit at the right of its header, as a tile''s. Set a picture or blackout there, plug the monitor in: the screen shows it. Unplug a monitor showing something and plug it back: it shows it again. Under the outline only its resolution; the take-out-of-profile button sits in its dashed number square. Double-click the outline: the square and outline turn red (audience), dashed still.',
    'Widget: no border or shadow until the pointer is over it. Drag any edge or corner: it keeps the monitors'' shape, tight round them; after a monitor is plugged in or out it fits again once the mouse is up.'
)) { [void]$md.AppendLine("- [ ] $item") }
[void]$md.AppendLine('')
[void]$md.AppendLine('## For review')
[void]$md.AppendLine('')
[void]$md.AppendLine('Send the zip in the test script''s folder (all of it in one file), with a line for each check by eye above: fine, or what looked wrong.')
Set-Content -Path (Join-Path $Out 'results.md') -Value $md.ToString() -Encoding UTF8

# Everything in one file to send, named for the version tested and when:
# seraphim_v0.2.1_demo_2026-11-24_14-05.zip (or _real_), in this script's folder.
$version = (Invoke-Cli @('version')).Json
$version = if ($version -and $version.seraphim) { $version.seraphim } else { 'unknown' }
$Zip = Join-Path $PSScriptRoot ("seraphim_v{0}_{1}_{2}.zip" -f $version, $Mode.ToLower(), $RunStart.ToString('yyyy-MM-dd_HH-mm'))
try {
    Compress-Archive -Path (Join-Path $Out '*') -DestinationPath $Zip -Force
    # Read back before the folder goes: every file is in it.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::OpenRead($Zip)
    try { $zipped = @($archive.Entries | Where-Object { $_.Name }).Count } finally { $archive.Dispose() }
    $files = @(Get-ChildItem -Path $Out -File -Recurse).Count
    if ($zipped -ne $files) { throw "$zipped of $files files zipped" }
} catch {
    Write-Host "Zipping failed: $($_.Exception.Message)"
    $Zip = $null
}
# Only what this run made: its report's folder, and the demo apps' own under %TEMP%. A folder
# given with -Out may hold other things: it stays.
if ($Zip -and $OwnOut) { Remove-Item -Path $Out -Recurse -Force -ErrorAction SilentlyContinue }
foreach ($id in $DemoPids) {
    Get-DemoDir $id | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ''
Write-Host ("{0} of {1} checks passed, {2} skipped." -f ($Results.Count - $failed.Count - $skipped.Count), ($Results.Count - $skipped.Count), $skipped.Count)
Write-Host ''
Write-Host "Everything from this run is in: $(if (Test-Path $Out) { $Out } else { $Zip })"
Write-Host '  results.md      the report (start here)'
Write-Host '  cli-log.txt     every seraphim-cli call and its answer'
Write-Host '  state-*.json    what every screen showed before and after'
Write-Host '  screen-*.png    the screens as Seraphim drew them'
Write-Host '  app-*.png       Seraphim''s own window (views\ too, in demo mode)'
Write-Host ("  app-logs\       Seraphim's log files from this run ({0} copied)" -f $copiedLogs)
Write-Host ''
Write-Host 'To collect for review:'
if ($Zip) {
    Write-Host "  1. This one file: $Zip"
} else {
    Write-Host "  1. The whole folder above (zipping it didn't work here)"
}
Write-Host '  2. A line for each "Check by eye" in results.md: fine, or what looked wrong.'
if ($failed.Count -gt 0) {
    Write-Host ("{0} check(s) failed; they're marked in results.md. The run itself finished." -f $failed.Count)
    # Kept open (a double-clicked script's window would close), so what failed can be
    # looked at on the screens and in the report first. The zip is already made.
    if (-not $NoPause -and [Environment]::UserInteractive) {
        Write-Host ''
        Read-Host 'Press Enter to close' | Out-Null
    }
}
# Failed checks are in the report, not the exit code: the run finished.
exit 0
