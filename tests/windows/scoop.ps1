# Install, update and remove the Scoop package. It changes the account that runs
# it, so use it only on a disposable computer.
param([string]$Manifest, [string]$Version)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Run this on a hosted runner.' }
$source = Resolve-Path $Manifest
$work = New-Item -ItemType Directory (Join-Path $env:RUNNER_TEMP 'scoop-test')
Set-Location $work
Invoke-RestMethod https://get.scoop.sh -OutFile install.ps1
.\install.ps1 -RunAsAdmin
$scoop = "$HOME\scoop"
$env:Path = "$scoop\shims;$env:Path"
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Scoop Apps\GladTerm.lnk"
function Check($what, $condition) {
    if (-not $condition) { throw "Failed: $what" }
    "OK: $what"
}
function Commit($message) {
    git -C bucket add .
    git -C bucket -c user.name=Test -c user.email=test@example.com commit -qm $message
}
function Installed { (Get-Content "$scoop\apps\gladterm\current\scoop-manifest.json" | ConvertFrom-Json).version }

git init -q -b master bucket
$null = New-Item -ItemType Directory bucket\bucket
$file = "$work\bucket\bucket\gladterm.json"
Copy-Item $source $file
Commit 'Add GladTerm'
scoop bucket add gladterm-test "file:///$("$work\bucket".Replace('\', '/'))"
scoop install gladterm-test/gladterm
Check 'version' ("$(gladterm --version)".StartsWith("GladTerm $Version ("))
Check 'shortcut' (Test-Path $shortcut)
Check 'scoop-install.json for the update notice' (Test-Path "$scoop\apps\gladterm\current\scoop-install.json")
$session = gladterm open --detach -- cmd.exe /k
Check 'session' ("$(gladterm list)".StartsWith("$session "))

# Checkver and autoupdate must arrive at the same manifest from an older one.
$text = [IO.File]::ReadAllText($file)
$older = $text.Replace($Version, '0.0.1') -replace '"hash": "[0-9a-f]{64}"', ('"hash": "' + '0' * 64 + '"')
[IO.File]::WriteAllText($file, $older)
& "$scoop\apps\scoop\current\bin\checkver.ps1" -App gladterm -Dir "$work\bucket\bucket" -Update
git -C bucket diff --stat
Check 'autoupdate' ([IO.File]::ReadAllText($file).Replace("`r`n", "`n").TrimEnd() -eq $text.Replace("`r`n", "`n").TrimEnd())

# The same files under a newer version.
[IO.File]::WriteAllText($file, $text.Replace("`"version`": `"$Version`"", '"version": "99.0.0"'))
Commit 'Update GladTerm'
scoop update
scoop update gladterm
Check 'no update beside a running session' ((Installed) -eq $Version)
Check 'session after the refusal' ("$(gladterm list)".StartsWith("$session "))
gladterm close $session
gladterm stop
Start-Sleep 2
scoop update gladterm
Check 'update' ((Installed) -eq '99.0.0')
Check 'version after the update' ("$(gladterm --version)".StartsWith("GladTerm $Version ("))
scoop uninstall gladterm
Check 'removal' (-not (Test-Path "$scoop\apps\gladterm") -and -not (Test-Path $shortcut))
