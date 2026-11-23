SERAPHIM {{VERSION}}
====================

Seraphim is a small program for Windows 11. It shows every screen connected to the
computer, with a live picture of each one and the details each screen reports about
itself. It can also arrange screens and save setups.

This is a test version. Changing display settings is turned off.

USE
---
Unpack this folder anywhere and run seraphim.exe. There is no installer.
Windows may say the program is unknown: choose "More info", then "Run anyway".
To look around without real screens, double-click "Seraphim demo.bat" (or run
seraphim.exe --demo). It uses made-up monitors and changes nothing.

seraphim-cli.exe prints the monitors and profiles as JSON for scripts; run
seraphim-cli help in a terminal.

Seraphim needs Windows 11 24H2 or later. It only uses the network to check for new
versions (Settings > Window & Tray can turn this off).

CHECK THE DOWNLOAD
------------------
In PowerShell, in the folder with the zip:

    (Get-FileHash .\{{ZIP}} -Algorithm SHA256).Hash.ToLower()

The result must be the same as the SHA-256 shown on GitHub (release notes, or the
build's Summary page).

CREDITS
-------
Dialectic Acheiropoieton of Heracles Papatheodorou and Claude.
Copyright (C) 2026 Heracles Papatheodorou. Free software under the GNU General Public
License, version 3 (LICENSE.txt); it comes with NO WARRANTY.
Icons: IBM Carbon, Apache-2.0 (licenses folder).
https://heracl.es/seraphim
