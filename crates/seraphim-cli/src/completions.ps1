# Tab completion for seraphim-cli in PowerShell. Load it from $PROFILE:
#   seraphim-cli completions powershell | Out-String | Invoke-Expression
Register-ArgumentCompleter -Native -CommandName 'seraphim-cli', 'seraphim-cli.exe' -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)
    $exe = $commandAst.CommandElements[0].ToString()
    $all = @($commandAst.CommandElements | Select-Object -Skip 1 | ForEach-Object { $_.ToString() })
    if ($wordToComplete -ne '' -and $all.Count -gt 0) { $all = @($all | Select-Object -SkipLast 1) }
    # The words before the one being completed, options and their values left out.
    $words = @()
    $skip = $false
    foreach ($w in $all) {
        if ($skip) { $skip = $false; continue }
        if ($w -in '--data', '--format', '--timeout') { $skip = $true; continue }
        if ($w -like '--*') { continue }
        $words += $w
    }
    $onOff = 'on', 'off', 'toggle'
    # The demo's own displays while completing for it.
    $demo = @($all | Where-Object { $_ -eq '--demo' } | Select-Object -First 1)
    # Display numbers, then the virtual screens' letters (while Seraphim runs).
    $screens = {
        $m = & $exe @demo displays 2>$null | ConvertFrom-Json
        $s = & $exe @demo state 2>$null | ConvertFrom-Json
        @($m.displays | ForEach-Object { "$($_.number)" }) + @($s.data.virtual_screens | ForEach-Object { $_.letter } | Where-Object { $_ })
    }
    $displays = { @(& $screens) + 'all', 'audience', 'focused' }
    $profiles = {
        $p = & $exe @demo profiles 2>$null | ConvertFrom-Json
        # A profile's name is data (profiles can be imported): anything but plain letters,
        # digits, dots, dashes and underscores goes in single quotes, its own doubled, so
        # a completed name is never run as code (PowerShell takes curly quotes as quotes too).
        @($p.profiles | ForEach-Object {
            if ($_.name -cmatch '^[A-Za-z0-9._-]+$') { $_.name } else { "'" + ($_.name -replace "['\u2018\u2019\u201A\u201B]", '$0$0') + "'" }
        })
    }
    $first = if ($words.Count -gt 0) { $words[0] } else { '' }
    $n = $words.Count
    $choices = switch ($first) {
        '' {
            'displays', 'watch', 'profiles', 'queue', 'validate', 'edid', 'projector', 'version', 'completions',
            'help', 'panic', 'blackout', 'pattern', 'media', 'mask', 'cameras', 'audience', 'timer',
            'clear', 'cue', 'volume', 'mute', 'sound', 'sync', 'live', 'focus', 'preview', 'profile', 'reset', 'state', 'screenshot',
            'restart', 'quit', 'identify', 'demo-display', 'window', 'setting', 'brightness', 'contrast', 'update',
            '--demo', '--data', '--pretty', '--format', '--start'
        }
        { $_ -in 'queue', 'validate' } { if ($n -eq 1) { & $profiles } }
        'watch' { if ($n -eq 1) { 'show' } }
        'profile' { if ($n -eq 1) { 'load', 'save', 'delete' } elseif ($n -eq 2) { & $profiles } }
        'edid' { if ($n -eq 1) { & $displays | Where-Object { $_ -match '^\d+$' } } }
        'projector' {
            if ($n -eq 2) { 'probe', 'status', 'on', 'standby', 'send' }
            elseif ($n -eq 3 -and $words[2] -in 'on', 'standby') { '--wait' }
        }
        { $_ -in 'panic', 'preview', 'identify', 'mute' } { if ($n -eq 1) { $onOff } }
        'blackout' {
            if ($n -eq 1) { @(& $displays) + 'others' }
            elseif ($n -eq 2 -and $words[1] -eq 'others') { & $displays }
            elseif ($n -eq 2 -or ($n -eq 3 -and $words[1] -eq 'others')) { $onOff }
        }
        'audience' { if ($n -eq 1) { & $displays } elseif ($n -eq 2) { $onOff } }
        'pattern' {
            if ($n -eq 1) { & $displays }
            elseif ($n -eq 2) { 'grid', 'charuco', 'color_bars', 'sync', 'black', 'white', 'gray', 'noise', 'none' }
        }
        'media' {
            if ($n -eq 1) { & $displays }
            elseif ($n -eq 2) { '1', '2', '3', '4', 'off', 'camera', 'open', 'play', 'pause', 'loop', 'mute', 'white', 'volume', 'fit', 'size', 'seek', 'position', 'rotate', 'mirror', 'subtitles' }
            elseif ($n -eq 3 -and $words[2] -in 'pause', 'loop', 'mute', 'white') { $onOff }
            elseif ($n -eq 3 -and $words[2] -eq 'fit') { 'fit', 'cover', 'stretch', 'tile' }
            elseif ($n -eq 3 -and $words[2] -eq 'position') { 'center' }
            elseif ($n -eq 3 -and $words[2] -eq 'subtitles') { 'off', 'track' }
            elseif ($n -eq 3 -and $words[2] -eq 'mirror') { 'horizontal', 'vertical', 'none' }
        }
        'mask' {
            if ($n -eq 1) { & $displays }
            elseif ($n -eq 2) { '16:9', '4:3', '2.39:1', '1:1', 'white', 'off' }
            elseif ($n -eq 3 -and $words[2] -eq 'white') { $onOff }
        }
        'timer' {
            if ($n -eq 1) { & $displays }
            elseif ($n -eq 2) { 'start', 'to', 'stopwatch', 'lap', 'clock', 'set', 'add', 'sub', 'pause', 'reset', 'message', 'white', 'off' }
            elseif ($n -eq 3 -and $words[2] -eq 'white') { $onOff }
        }
        'clear' {
            if ($n -eq 1) { & $displays }
            elseif ($n -eq 2) { 'timer', 'media', 'mask', 'pattern', 'all', 'focused' }
        }
        'focus' {
            $to = 'timer', 'media', 'mask', 'pattern', 'next', 'back', 'off'
            if ($n -eq 1) { @(& $screens) + $to }
            elseif ($n -eq 2 -and $words[1] -notin $to) { $to }
        }
        'cue' { if ($n -eq 1) { 'heads-up', 'times-up', 'fade-out' } elseif ($n -eq 2) { $onOff } }
        'live' {
            if ($n -eq 1) { & $displays }
            elseif ($n -eq 2 -and $words[1] -eq 'focused') { $onOff + 'timer', 'media', 'mask', 'pattern', 'all' }
            elseif ($n -eq 2) { 'timer', 'media', 'mask', 'pattern', 'all', 'focused' }
            elseif ($n -eq 3) { $onOff }
        }
        'screenshot' { if ($n -eq 1) { & $displays } elseif ($n -eq 3) { '--replace' } }
        { $_ -in 'brightness', 'contrast' } { if ($n -eq 1) { & $displays } }
        'sound' {
            if ($n -eq 1) { '0', 'stop' }
            elseif ($n -eq 2 -and $words[1] -eq '0') { 'play', 'stop', 'shuffle' }
            elseif ($n -eq 2 -and $words[1] -eq 'stop') { 'all' }
            elseif ($n -eq 2) { 'back', 'stop', 'loop' }
            elseif ($n -eq 3 -and $words[2] -eq 'loop') { $onOff }
        }
        'sync' {
            if ($n -eq 1) { 'settings', 'videos', 'offset' }
            elseif ($words[1] -eq 'offset') { }
            elseif ($n -eq 2) { & $displays }
            elseif ($n -eq 3) { $onOff }
        }
        'reset' { if ($n -eq 1) { 'queue', 'preview', 'blackouts' } }
        'window' { if ($n -eq 1) { 'show', 'hide', 'widget' } }
        'setting' {
            if ($n -eq 1) {
                'hide_from_capture', 'maximize_across', 'check_updates', 'update_channel', 'start_with_windows',
                'remember_geometry', 'widget_transparent', 'windows_follow', 'fade_ms', 'keep_awake', 'timer_warning_min'
            } elseif ($n -eq 2) {
                switch ($words[1]) {
                    'update_channel' { 'stable', 'prerelease' }
                    'fade_ms' { '250', '500', '1000', '2000', '3000' }
                    'timer_warning_min' { '0', '1', '2', '3', '4', '5', '7', '10', '15', '20', '30' }
                    default { 'on', 'off' }
                }
            }
        }
        'update' { if ($n -eq 1) { 'check', '--wait' } }
        'displays' { if ($n -eq 1) { '--ddc' } }
        'completions' { if ($n -eq 1) { 'powershell' } }
    }
    @($choices) | Where-Object { $_ -like "$wordToComplete*" } | ForEach-Object {
        [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)
    }
}
