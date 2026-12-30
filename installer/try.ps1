# Installs Pier as its own update does (no window), uses it, and removes it. For GitHub's machine: on a PC where Pier is
# installed, this would replace it, then remove it.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Only on GitHub: it would remove the Pier installed here' }
$root = Split-Path $PSScriptRoot
$app = "$env:LOCALAPPDATA\Programs\Pier"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Pier.lnk"
function Invoke-Quiet($program) {
    $p = Start-Process $program '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/NOCLOSEAPPLICATIONS' -Wait -PassThru
    if ($p.ExitCode) { throw "$program ended with $($p.ExitCode)" }
}
# Twice: the second is an update.
Invoke-Quiet "$root\target\installer\pier-setup.exe"
Invoke-Quiet "$root\target\installer\pier-setup.exe"
foreach ($f in "$app\pier.exe", "$app\license.txt", "$app\third-party.txt", $menu) { if (-not (Test-Path $f)) { throw "$f is missing" } }
$bytes = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$app\pier.exe"))
if ($bytes -match '(?i)vcruntime140') { throw 'pier.exe needs vcruntime140.dll' }

# It makes a document and reads it back.
$md, $docx, $txt = "$env:RUNNER_TEMP\a.md", "$env:RUNNER_TEMP\a.docx", "$env:RUNNER_TEMP\said.txt"
'# Harbour' | Set-Content $md
$p = Start-Process "$app\pier.exe" 'document', 'make', $md, $docx -Wait -PassThru
if ($p.ExitCode) { throw "pier.exe made no document ($($p.ExitCode))" }
$p = Start-Process "$app\pier.exe" 'document', 'read', $docx -Wait -PassThru -RedirectStandardOutput $txt
if ($p.ExitCode -or (Get-Content -Raw $txt) -notmatch 'Harbour') { throw "pier.exe did not read it back ($($p.ExitCode))" }

# Its settings outlive it.
$mine = "$env:APPDATA\pier\settings.json"
New-Item -ItemType Directory -Force (Split-Path $mine) | Out-Null
'{}' | Set-Content $mine
Invoke-Quiet "$app\unins000.exe"
# The uninstaller ends from a copy of itself, a moment later.
for ($i = 0; (Test-Path "$app\pier.exe") -and $i -lt 50; $i++) { Start-Sleep -Milliseconds 200 }
if ((Test-Path "$app\pier.exe") -or (Test-Path $menu)) { throw 'something is left of Pier' }
if (-not (Test-Path $mine)) { throw 'its settings went with it' }
'installed, updated, used and removed'
