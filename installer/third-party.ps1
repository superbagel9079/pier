# The licences of what pier.exe holds: its crates' own files, as cargo has them, and the font's.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
New-Item -ItemType Directory -Force "$root\target\installer" | Out-Null
$out = [Collections.Generic.List[string]]::new()
$json = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'cargo metadata failed' }
$packages = ($json | ConvertFrom-Json).packages | Where-Object name -ne 'pier' | Sort-Object name, version
foreach ($p in $packages) {
    $out.Add("==== $($p.name) $($p.version), $($p.license) $($p.repository)")
    Get-ChildItem (Split-Path $p.manifest_path) -File | Where-Object Name -match '^(licen[sc]e|copying|notice|unlicense)' |
        ForEach-Object { $out.Add([IO.File]::ReadAllText($_.FullName).Trim()) }
}
$out.Add('==== JetBrains Mono')
$out.Add([IO.File]::ReadAllText("$root\assets\fonts\JetBrainsMono-OFL.txt").Trim())
$out.Add('==== Lucide icons, ISC, https://lucide.dev/license')
[IO.File]::WriteAllText("$root\target\installer\third-party.txt", ($out -join "`r`n`r`n"))
"$($packages.Count) packages"
