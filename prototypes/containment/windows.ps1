# Runs as an ordinary user (see the workflow), so everything here works without administrator rights.
# Part is 'rights' or the name of a graphics driver.
param($Tools, $Part)
$ErrorActionPreference = 'Continue'
$fence = "$Tools\fence.exe"; $probe = "$Tools\probe.exe"
$env:REAL_HOME = $env:USERPROFILE
$env:GAME = 'D:\lib\game'; $env:SAVE = "$env:APPDATA\Godot\app_userdata\FenceTest"
$env:DRIVE = 'D:\drive'; $env:STEAMLIKE = 'C:\Program Files (x86)\Steam'
$env:STEAMCLIENT = "$env:STEAMLIKE\steamclient64.dll"
$reports = 'D:\reports'
"I am:"; whoami /groups | Select-String 'Label|Administrators'

foreach ($d in "$env:GAME\mods", $env:SAVE, $reports, "$env:USERPROFILE\Documents", "$env:USERPROFILE\Desktop", "$env:LOCALAPPDATA\FakeBrowser") { mkdir $d -Force | Out-Null }
'x' > "$env:GAME\game.txt"; 'x' > "$env:SAVE\save.txt"; 'x' > "$env:DRIVE\file.txt"
'x' > "$env:USERPROFILE\Documents\secret.txt"; 'x' > "$env:LOCALAPPDATA\FakeBrowser\cookies"
$sids = & $fence sid
foreach ($d in $env:GAME, $env:SAVE, $reports) {
  foreach ($s in $sids) { icacls $d /grant "*${s}:(OI)(CI)M" | Select-Object -Last 1 }
  icacls $d /setintegritylevel '(OI)(CI)low' | Select-Object -Last 1
}
$victim = Start-Process $probe serve -PassThru -WindowStyle Hidden
$env:VICTIM = $victim.Id

if ($Part -eq 'rights') {
"Waiting for Steam to answer an ordinary program"
$env:LABEL = 'wait'
for ($i = 0; $i -lt 60; $i++) {
  & $fence medium 20 "$probe $reports\wait.txt steam"
  if (Select-String 'talk to Steam: YES' "$reports\wait.txt" -Quiet) { break }
  Start-Sleep 5
}
"$(Get-Date -f T) $(Get-Content "$reports\wait.txt")"
Get-Process steam* | Format-Table Id, SessionId, Name
foreach ($m in 'medium', 'low', 'fenced', 'fenced-low', 'appcontainer') {
  "`n===== $m"
  $env:LABEL = $m
  & $fence $m 180 "$probe $reports\$m.txt"
  "$(Get-Date -f T) exit $LASTEXITCODE"
  Get-Content "$reports\$m.txt"
}
} else {

$godot = (Get-Item D:\godot\Godot*win64.exe).FullName
$sids | ForEach-Object { icacls D:\godot /grant "*${_}:(OI)(CI)M" | Select-Object -Last 1 }
  $driver = $Part
  $method = if ($driver -eq 'd3d12') { 'forward_plus' } else { 'gl_compatibility' }
  foreach ($m in 'medium', 'low', 'fenced', 'fenced-low', 'appcontainer', 'shim') {
    "`n===== Godot, $driver, $m"
    $env:LABEL = "$driver-$m"
    $env:DMM_FENCED = '1'; $mode = $m
    if ($m -eq 'shim') { $env:DMM_FENCED = $null; $env:DMM_MODE = 'fenced'; $mode = 'medium' }
    & $fence $mode 90 "$godot --path D:\godot\project --rendering-method $method --rendering-driver $driver --log-file $reports\godot-$env:LABEL.log"
    "exit $LASTEXITCODE (7 is right)"
    Get-Content "$env:SAVE\report-$env:LABEL.txt"
    if ($LASTEXITCODE -ne 7) { Get-Content "$reports\godot-$env:LABEL.log" -Tail 25; Get-Process Godot* | Stop-Process -Force }
  }
}
Stop-Process $victim
