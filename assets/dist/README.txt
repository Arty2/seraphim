ꙮ SERAPHIM
==========

https://heracl.es/seraphim
Version {{VERSION}} · {{WHEN}} {{DATE}} · build {{BUILD}}

Seraphim is a show-control app for Windows 11 that embraces the desktop. Easy to use,
yet capable. It shows every screen connected to the computer, live, and what each screen says
about itself. With it you can:
  - arrange screens and save setups,
  - black out screens,
  - show clocks, countdowns, masks, pictures and test patterns,
  - move and resize other apps' windows,
  - play sound cues from a soundboard.

This is a test version. Changing display settings is turned off.

HOW TO USE
----------
Unpack this folder anywhere and run seraphim.exe. There is no installer.
Unpack each new version into a new, empty folder, not over an older one: files from an
older version would get in the way. Your settings and your own sounds are kept in
%APPDATA%\Seraphim, so they carry over.
Windows may say that the program is unknown. If it does, choose "More info", then
"Run anyway".
To try Seraphim without real screens, double-click "seraphim.exe--demo.bat" (or run
seraphim.exe --demo). It uses made-up monitors and changes nothing.

The assets folder holds Seraphim's sounds and patterns. You can change these files.

  assets\sounds\     The soundboard. There is one file for each button. A file's
                     number is its button: 01_ding.wav is button 1. Only the number
                     counts, so you can name the rest of the file as you like.
                     Ctrl+1 to Ctrl+9 play the first nine buttons. Ctrl+Shift with the
                     same digit stops that sound. Ctrl+0 stops any sound.
                     To change a button's sound, replace its file and keep the number.
                     Sounds you drop on the soundboard are kept in
                     %APPDATA%\Seraphim\assets\sounds, where they take the place of
                     the shipped ones with the same number.
                     The countdown rings button 1 (the ding) and button 2 (the bell).
                     A button can also hold an M3U playlist of files or streams. Its key
                     plays the next entry, and Ctrl+Shift goes back one.
  assets\patterns\   The test patterns that are pictures, as SVG files. They are
                     numbered in the order the arrow keys go through them, from
                     01_grid.svg to 05_gray-50.svg. To change a pattern, replace its
                     file and keep the number. If a file is missing, that pattern shows
                     black. Your own SVGs numbered 07 to 99 become extra patterns, after
                     the built-in ones.

If you move Seraphim, move the assets folder with it.

seraphim-cli.exe prints the monitors and profiles as JSON for scripts; run
seraphim-cli help in a terminal.

TESTING
-------
testing\TESTING.md is the checklist. Two scripts beside it run the automatic part. Run
them in PowerShell, from the testing folder:

    .\seraphim-demo-test.ps1     on made-up monitors; nothing on your screens changes
    .\seraphim-real-test.ps1     on your monitors, without asking; puts everything back

When a script ends, it says what to send: a file named
seraphim_v<version>_<demo or real>_<date>_<time>.zip, in the testing folder.
Windows blocks scripts that were downloaded. If it refuses to run them, first run these
two lines in the same PowerShell window:

    Get-ChildItem *.ps1 | Unblock-File
    Set-ExecutionPolicy -Scope Process Bypass

Seraphim needs Windows 11 24H2 or later. It uses the internet only to check for new
versions. You can turn this off in Settings > Window & Tray.

CHECK THE DOWNLOAD
------------------
In PowerShell, in the folder with the release zip:

    (Get-FileHash .\{{ZIP}} -Algorithm SHA256).Hash.ToLower()

or, for seraphim.exe itself:

    (Get-FileHash .\seraphim.exe -Algorithm SHA256).Hash.ToLower()

The zip's must be the same as the SHA-256 GitHub shows beside it on the release's page,
under Assets; seraphim.exe's, as the one on the build's Summary page.

CREDITS
-------
Dialectic Acheiropoieton of Heracles Papatheodorou and Claude.
Copyright (C) 2026 Heracles Papatheodorou. Free software under the GNU General Public
License, version 3 (licenses\LICENSE.txt); it comes with NO WARRANTY.
Icons: IBM Carbon, Apache-2.0 (licenses folder).
Demo film: from Big Buck Bunny, (c) 2008 Blender Foundation, CC BY 3.0 (licenses folder).
