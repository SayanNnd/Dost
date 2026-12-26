# Installs the public release v0.1, gives it settings, tasks, memory and numbers of a user, and installs the new Dost over it.
# Then the new Dost starts, and everything must still be there. The computer of GitHub is thrown away after the run.
$ErrorActionPreference = 'Stop'
function Stop-Dost { Get-Process Dost -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 2 }
Stop-Dost
$program = "$env:LOCALAPPDATA\Dost\Dost.exe"
$new = Get-Item dist\Dost-Setup-*.exe
Start-Process "$env:LOCALAPPDATA\Dost\uninstall.exe" -ArgumentList '/S' -Wait
Start-Sleep 5 # The uninstaller goes on in a copy of itself.
for ($i = 0; (Test-Path $program) -and $i -lt 30; $i++) { Start-Sleep 1 }
if (Test-Path $program) { throw 'The first Dost is still installed' }

gh release download v0.1 --repo SayanNnd/Dost --pattern 'Dost-Setup-*.exe' --dir old
if ($LASTEXITCODE) { throw 'The old release did not download' }
Start-Process (Get-Item old\Dost-Setup-*.exe) -ArgumentList '/S' -Wait
$before = (Get-FileHash $program).Hash

$data = "$env:APPDATA\Dost"
New-Item -ItemType Directory -Force $data | Out-Null
Add-Type -AssemblyName System.Security
$secret = [Text.Encoding]::UTF8.GetBytes('practice-key')
$key = [Convert]::ToBase64String([Security.Cryptography.ProtectedData]::Protect($secret, $null, 'CurrentUser'))
$today = Get-Date -Format 'yyyy-MM-dd'
@{
  'settings.json' = @{ key = $key; language = 'ta-IN'; mascot = 'mithu'; size = 'large'; spokenReplies = $false; startWithComputer = $false } | ConvertTo-Json
  'later.json'    = '[{"id":"a","task":"Bijli ka bill","at":4000000000000,"repeat":"none"}]'
  'usage.json'    = "{`"$today`":{`"models`":{`"chat`":{`"requests`":7,`"input`":7000}},`"asked`":3}}"
}.GetEnumerator() | ForEach-Object { [IO.File]::WriteAllText("$data\$($_.Key)", $_.Value) }

Start-Process $new -ArgumentList '/S' -Wait
if ((Get-FileHash $program).Hash -eq $before) { throw 'The new Dost did not replace the old one' }
$dost = Start-Process $program -PassThru
Start-Sleep 12
if ($dost.HasExited) { throw "The new Dost ended with $($dost.ExitCode)" }
Stop-Dost

$settings = Get-Content "$data\settings.json" -Raw | ConvertFrom-Json
$later = @(Get-Content "$data\later.json" -Raw | ConvertFrom-Json)
$usage = Get-Content "$data\usage.json" -Raw | ConvertFrom-Json
$kept = [Security.Cryptography.ProtectedData]::Unprotect([Convert]::FromBase64String($settings.key), $null, 'CurrentUser')
$checks = [ordered]@{
  'key'      = [Text.Encoding]::UTF8.GetString($kept) -eq 'practice-key'
  'language' = $settings.language -eq 'ta-IN'
  'bird'     = $settings.mascot -eq 'mithu'
  'size'     = $settings.size -eq 'large'
  'switches' = $settings.spokenReplies -eq $false -and $settings.startWithComputer -eq $false
  'tasks'    = $later.Count -eq 1 -and $later[0].task -eq 'Bijli ka bill'
  'numbers'  = $usage.$today.models.chat.requests -eq 7 -and $usage.$today.asked -eq 3
}
$checks.GetEnumerator() | ForEach-Object { "$($_.Key): $($_.Value)" }
if ($checks.Values -contains $false) { throw 'The upgrade lost something' }
