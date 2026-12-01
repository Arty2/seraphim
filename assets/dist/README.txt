ꙮ SERAPHIM
==========

https://heracl.es/seraphim
Version {{VERSION}} · {{WHEN}} {{DATE}} · build {{BUILD}}

Seraphim is a show-control app for Windows 11 that embraces the desktop.
It shows every screen connected to the computer, live, with what each one reports about
itself, and puts what's on them in your hands: arrange screens and save setups, black
screens out, put up clocks, countdowns, masks, pictures and test patterns, move and
shape other apps' windows, and play cues from a soundboard.

This is a test version. Changing display settings is turned off.

HOW TO USE
----------
Unpack this folder anywhere and run seraphim.exe. There is no installer.
Windows may say the program is unknown: choose "More info", then "Run anyway".
To look around without real screens, double-click "seraphim.exe--demo.bat" (or run
seraphim.exe --demo). It uses made-up monitors and changes nothing.

The assets folder holds Seraphim's sounds and patterns, as files you can change:
  assets\sounds\     the soundboard, one file per button, numbered (01_ding.wav,
                     02_bells.wav, 03_announcement.wav, then 04 onwards for your own;
                     Ctrl+1 ... Ctrl+9 play the first nine, Ctrl+Shift stops one, Ctrl+0
                     stops any). Only the number counts: name the rest as you like.
                     Replace a file, keeping its number, to change that button's sound;
                     the countdown rings 01 and 02. An M3U playlist plays its files or
                     streams: the key goes to the next, Ctrl+Shift back.
  assets\patterns\   the test patterns that are pictures, as SVG files numbered in the
                     order the arrow keys go through them (01_black.svg ...
                     04_color-bars.svg). Replace one, keeping its number, to change that
                     pattern; a missing one shows black.
Keep the folder beside seraphim.exe when moving it.

seraphim-cli.exe prints the monitors and profiles as JSON for scripts; run
seraphim-cli help in a terminal.

TESTING
-------
TESTING.md is the checklist. Two scripts run the automatic part of it, in PowerShell
from this folder:

    .\seraphim-demo-test.ps1     on made-up monitors; nothing on your screens changes
    .\seraphim-real-test.ps1     on your monitors, without asking; puts everything back

Each ends by saying what to send: a seraphim_v<version>_<date>_<time>.zip next to its
report folder. If Windows refuses to run them (downloaded scripts are blocked), first
run, in the same PowerShell window:

    Get-ChildItem *.ps1 | Unblock-File
    Set-ExecutionPolicy -Scope Process Bypass

Seraphim needs Windows 11 24H2 or later. It only uses the network to check for new
versions (Settings > Window & Tray can turn this off).

CHECK THE DOWNLOAD
------------------
In PowerShell, in the folder with the release zip:

    (Get-FileHash .\{{ZIP}} -Algorithm SHA256).Hash.ToLower()

or, for seraphim.exe itself:

    (Get-FileHash .\seraphim.exe -Algorithm SHA256).Hash.ToLower()

The result must be the same as the SHA-256 shown on GitHub (the release's .sha256 file
and notes, or the build's Summary page).

CREDITS
-------
Dialectic Acheiropoieton of Heracles Papatheodorou and Claude.
Copyright (C) 2026 Heracles Papatheodorou. Free software under the GNU General Public
License, version 3 (licenses\LICENSE.txt); it comes with NO WARRANTY.
Icons: IBM Carbon, Apache-2.0 (licenses folder).
