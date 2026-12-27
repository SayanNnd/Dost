# Gives a Windows machine of GitHub a second display with its own scale, for the tests with two displays. Never run it on your own computer:
# it installs a driver. The driver is https://github.com/VirtualDrivers/Virtual-Display-Driver, and it is signed.
param([int]$Scale = 150)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This script is only for a machine of GitHub.' }
$at = Join-Path $env:RUNNER_TEMP 'second-display'
New-Item -ItemType Directory -Force $at, C:\VirtualDisplayDriver | Out-Null
foreach ($file in @(
    @{ Url = 'https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/download/26.12.3/VirtualDisplayDriver-x64.Driver.Only.zip'; Sha256 = '9238068c6288e05445381e7bfb111d71e1a554d44f5f9293d5156d181c83c066' },
    @{ Url = 'https://github.com/nefarius/nefcon/releases/download/v1.14.0/nefcon_v1.14.0.zip'; Sha256 = 'a15557da24a9efca203158de3b43b0eaf982db231f0194031f1ed428bc13e669' }
  )) {
  $zip = Join-Path $at (Split-Path $file.Url -Leaf)
  Invoke-WebRequest $file.Url -OutFile $zip
  if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $file.Sha256) { throw "$zip is not the file that we looked at." }
  Expand-Archive $zip $at -Force
}
Copy-Item "$at\vdd_settings.xml" C:\VirtualDisplayDriver
# Windows asks before it trusts a new publisher, and nobody is here to answer.
$signers = [Security.Cryptography.X509Certificates.X509Certificate2Collection]::new()
$signers.Import([IO.File]::ReadAllBytes("$at\MttVDD.cat"))
$trusted = [Security.Cryptography.X509Certificates.X509Store]::new('TrustedPublisher', 'LocalMachine')
$trusted.Open('ReadWrite')
$signers | ForEach-Object { $trusted.Add($_) }
$trusted.Close()
& "$at\x64\nefconw.exe" install "$at\MttVDD.inf" 'Root\MttVDD' | Out-Host
Install-Module DisplayConfig -RequiredVersion 6.1.0 -Force -AllowClobber -Scope CurrentUser
$second = $null
foreach ($try in 1..15) {
  Start-Sleep 2
  $second = Get-DisplayInfo | Where-Object { $_.Active -and -not $_.Primary } | Select-Object -First 1
  if ($second) { break }
}
if (-not $second) { throw 'The second display did not come.' }
Set-DisplayScale -DisplayId $second.DisplayId -Scale $Scale
Start-Sleep 2
Get-DisplayInfo | ForEach-Object { "$($_.DisplayName): $($_.Mode) at $($_.Position), scale $((Get-DisplayScale -DisplayId $_.DisplayId).CurrentScale) %" }
