# Runs the trial program against a stand-in game, as an ordinary user, and checks that nothing
# outside its own folder changed, also when it is stopped halfway.
$ErrorActionPreference = 'Continue'; $PSStyle.OutputRendering = 'PlainText'
$game = 'D:\lib\Defilade'; $save = "$env:APPDATA\Godot\app_userdata\Defilade"; $trial = 'D:\Fence trial'
$env:DMM_TRIAL_STEAM = 'C:\Program Files (x86)\Steam'; $env:REAL_HOME = $env:USERPROFILE
mkdir $save, "$env:USERPROFILE\Documents", "$env:USERPROFILE\Desktop" -Force | Out-Null
'the real save' > "$save\real.txt"; 'x' > "$env:USERPROFILE\Documents\secret.txt"

# Every permission, attribute and content, so that any change shows.
function State {
  $files = Get-ChildItem $game, $save -Recurse -Force
  foreach ($f in @($files) + (Get-Item $game, $save, $env:DMM_TRIAL_STEAM, 'D:\lib', "$env:USERPROFILE\Documents")) {
    $hash = if ($f.PSIsContainer) { '' } else { (Get-FileHash $f.FullName).Hash }
    "$($f.FullName) | $($f.Attributes) | $((Get-Acl $f.FullName).Sddl) | $hash"
  }
  "packages: $((Get-ChildItem "$env:LOCALAPPDATA\Packages" -ErrorAction SilentlyContinue).Name)"
}
$bad = 0
function Compare-State($when) {
  $now = State
  $diff = Compare-Object $before $now
  if ($diff) { "CHANGED $when"; $diff | Format-List | Out-String; $script:bad++ } else { "nothing outside the trial changed: $when ($($now.Count) things)" }
}
$before = State

"Waiting for Steam"
for ($i = 0; $i -lt 60; $i++) {
  & D:\tools\probe.exe D:\reports\wait.txt steam
  if (Select-String 'talk to Steam: YES' D:\reports\wait.txt -Quiet) { break }
  Start-Sleep 5
}
foreach ($letter in 'a', 'b', 'c', 'd') {
  "`n===== $letter"
  $env:LABEL = $letter
  (@($letter) + @('y') * 8 + 'a note') -join "`r`n" | Set-Content D:\reports\answers.txt
  cmd /c "`"$trial\Fence trial.exe`" $game < D:\reports\answers.txt"
  Compare-State "after $letter"
}
"`n===== folders Explorer shows"
(New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.LocationURL }
"`n===== stopped halfway"
$env:STAY = '60'
'b' | Set-Content D:\reports\answers.txt
$p = Start-Process "$trial\Fence trial.exe" $game -RedirectStandardInput D:\reports\answers.txt -RedirectStandardOutput D:\reports\half.txt -PassThru
Start-Sleep 12
"game running: $([bool](Get-Process Defilade -ErrorAction SilentlyContinue)), linked: $(Test-Path "$trial\trial\game\Defilade.pck")"
$p | Stop-Process -Force; Get-Process Defilade -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 2
Compare-State 'after being stopped halfway'
'x' | Set-Content D:\reports\answers.txt
cmd /c "`"$trial\Fence trial.exe`" $game < D:\reports\answers.txt"
"trial folder left: $(Test-Path "$trial\trial")"
if (Test-Path "$trial\trial") { $bad++ }
Compare-State 'after cleaning up'
"`n===== Send this.txt"
Get-Content "$trial\Send this.txt"
$good = (Select-String 'with code 7 ' "$trial\Send this.txt").Count
"rounds that ran to the end: $good of 4"
if ($good -ne 4) { $bad++ }
foreach ($want in 'opened the mods folder', 'ignored a repeated request', "didn't open the mods folder: a mod put") {
  $n = (Select-String $want "$trial\Send this.txt" -SimpleMatch).Count
  "$want`: $n times"; if ($n -ne 3) { $bad++ } # in B, C and D
}
# The guard has to reach the program outside with the fence (D) and without it (C).
$n = (Select-String '^\d+ x Web' "$trial\Send this.txt").Count
"told outside of the web request: $n times"; if ($n -ne 2) { $bad++ }
"problems: $bad"
