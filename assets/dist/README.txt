SERAPHIM {{VERSION}}
====================

See every connected monitor live, with what each one reports about itself.
Arrange, tune and save display setups. A small app for Windows 11.

Project page: https://heracl.es/seraphim
Source:       https://github.com/Arty2/oculi


REQUIREMENTS
------------
Windows 11 24H2 or later, x64.


RUNNING
-------
Seraphim is portable: there's no installer. Extract this folder anywhere and run
seraphim.exe. Windows SmartScreen may warn that the app is unrecognised (it isn't
code-signed yet): choose "More info", then "Run anyway".

Settings and profiles go to %APPDATA%\Seraphim, logs to %LOCALAPPDATA%\Seraphim\logs.
To keep everything next to the exe instead, create an empty file named "portable"
beside seraphim.exe: settings, profiles and logs then go to a "data" folder there.

To look around without touching your displays, start it with --demo
(made-up monitors, settings in a temporary folder).

Seraphim never connects to the network. To remove it, delete this folder and the
folders above.


VERIFYING THIS DOWNLOAD
-----------------------
Every build publishes the SHA-256 hash of its zip: on the GitHub release page (in the
notes and in SHA256SUMS.txt), or for test builds in the run's Summary on GitHub, next
to a {{ZIP}}.sha256 file.

In PowerShell, in the folder holding the zip:

    (Get-FileHash .\{{ZIP}} -Algorithm SHA256).Hash.ToLower()

The result must match the published hash exactly. Compare it with the hash shown on
GitHub, not only with a file that came in the same download.

To check seraphim.exe after extracting, compare

    (Get-FileHash .\seraphim.exe -Algorithm SHA256).Hash.ToLower()

with the hash in seraphim.exe.sha256 (in this folder) and on GitHub.

Once the repository is public, builds also carry a signed provenance attestation:

    gh attestation verify .\{{ZIP}} --repo Arty2/oculi


CREDITS
-------
Dialectic Acheiropoieton of Heracles Papatheodorou and Claude.

Seraphim is released under the MIT Licence (LICENSE.txt).
Icons: IBM Carbon Icons, Apache-2.0 (licenses\IBM-Carbon-Icons-Apache-2.0.txt).
