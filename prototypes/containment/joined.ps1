# Runs joined.exe in a separate copy of a stand-in game, as an ordinary user.
$ErrorActionPreference = 'Continue'; $PSStyle.OutputRendering = 'PlainText'
$copy = 'D:\copy'; $game = "$copy\game"; $sentry = "$game\libsentry.windows.release.x86_64.dll"
$env:DMM_TRIAL_STEAM = 'C:\Program Files (x86)\Steam'; $env:REAL_HOME = $env:USERPROFILE
mkdir "$env:USERPROFILE\Documents", "$env:USERPROFILE\Desktop" -Force | Out-Null
'x' > "$env:USERPROFILE\Documents\secret.txt"
$bad = 0
function Check($ok, $what) { if ($ok) { "ok    $what" } else { "WRONG $what"; $script:bad++ } }
function Joined { cmd /c "`"$game\joined.exe`" $args > D:\reports\joined-out.txt 2>&1"; $LASTEXITCODE }
function Use-Folders($name) { $env:APPDATA = "$copy\data-$name"; $env:LOCALAPPDATA = "$copy\local-$name"; $env:LABEL = $name; $env:JOINED = $name }

for ($i = 0; $i -lt 60; $i++) {
  & D:\tools\probe.exe D:\reports\wait.txt steam
  if (Select-String 'talk to Steam: YES' D:\reports\wait.txt -Quiet) { break }
  Start-Sleep 5
}
$first = (Get-FileHash $sentry).Hash; $theirs = $env:APPDATA
Check ((Joined) -eq 90) 'refuses before it is prepared'
Check ((Joined --prepare) -eq 0) 'prepares'
Check ((Joined --prepare) -eq 90) 'refuses to prepare twice'
Check ((Joined) -eq 90) "refuses to use the player's own saves ($theirs)"
foreach ($mode in 'none', 'guard', 'fence', 'both') {
  "`n===== $mode"
  Use-Folders $mode
  $code = Joined
  $out = Get-Content D:\reports\joined-out.txt -Raw; $out
  Check ($code -eq 7) "$mode`: passes on the game's code ($code)"
  Check ($out -match 'need  save: YES') "$mode`: passes on what the game prints"
  # Opening the folder needs our program outside, which only plays along with fence or guard.
  $needs = [regex]::Matches($out, 'need .*: no .*').Value | Where-Object { $_ -notmatch 'draw a 3D' }
  Check (-not $needs) "$mode`: everything the game needs works $needs"
  if ($mode -in 'fence', 'both') { Check (-not ($out -match 'stop .*: YES')) "$mode`: other folders are closed" }
  $report = Get-ChildItem "$copy\joined-reports\*.txt" -Exclude *only-for-you* | Sort-Object LastWriteTime | Select-Object -Last 1 | Get-Content -Raw
  Check ($report -match "^$mode, closed") "$mode`: writes a report"
  if ($mode -in 'guard', 'both') {
    $report
    Check ($report -match '\(steam\) ready' -and $report -notmatch '\(steam\) missing') "$mode`: the guard, the doors and the Steam part are ready"
    Check ($report -match '\d x Web' -and $report -match 'a name ending in \.com') "$mode`: the web request is noticed, without its name"
    Check ($report -cnotmatch '1\.1\.1\.1|example\.com|STOP') "$mode`: no address in the report"
  } else { Check ($report -notmatch '\(door\)|\(steam\)') "$mode`: no guard" }
}
Check ((Joined --undo) -eq 0) 'undoes'
Check ((Get-FileHash $sentry).Hash -eq $first) 'the library is the one from before'
Check ((Joined) -eq 90) 'refuses afterwards'
"problems: $bad"
