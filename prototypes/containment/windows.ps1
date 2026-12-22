# Runs as an ordinary user (see the workflow), so everything here works without administrator rights.
# Part is 'rights' or the name of a graphics driver.
param($Tools, $Part)
$ErrorActionPreference = 'Continue'; $PSStyle.OutputRendering = 'PlainText'
$fence = "$Tools\fence.exe"; $probe = "$Tools\probe.exe"
$env:REAL_HOME = $env:USERPROFILE
$env:GAME = 'D:\lib\game'; $env:SAVE = "$env:APPDATA\Godot\app_userdata\FenceTest"
$env:DRIVE = 'D:\drive'; $env:STEAMLIKE = 'C:\Program Files (x86)\Steam'
$env:STEAMCLIENT = "$env:STEAMLIKE\steamclient64.dll"
$reports = 'D:\reports'
"I am:"; whoami /groups | Select-String 'Label'

foreach ($d in "$env:GAME\mods", $env:SAVE, $reports, "$env:USERPROFILE\Documents", "$env:USERPROFILE\Desktop", "$env:LOCALAPPDATA\FakeBrowser") { mkdir $d -Force | Out-Null }
'x' > "$env:GAME\game.txt"; 'x' > "$env:SAVE\save.txt"; 'x' > "$env:DRIVE\file.txt"
'x' > "$env:USERPROFILE\Documents\secret.txt"; 'x' > "$env:LOCALAPPDATA\FakeBrowser\cookies"
& $fence read $env:GAME
foreach ($d in "$env:GAME\mods", $env:SAVE, $reports, 'D:\godot') { & $fence change $d }
icacls $reports /setintegritylevel '(OI)(CI)low' | Select-Object -Last 1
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
"files in Steam's folder: $((Get-ChildItem $env:STEAMLIKE -Recurse -File).Count)"
& $fence nochange $env:STEAMLIKE
Get-Process steam* | Format-Table Id, SessionId, Name
foreach ($m in 'medium', 'low', 'fenced', 'tight', 'tighter', 'appcontainer') {
  "`n===== $m"
  $env:LABEL = $m
  & $fence $m 60 "$probe $reports\$m.txt"
  "$(Get-Date -f T) exit $LASTEXITCODE"
  Get-Content "$reports\$m.txt"
  "on the Desktop: $((Get-ChildItem "$env:USERPROFILE\Desktop\*-$m.txt").Name)"
}
} else {

$godot = (Get-Item D:\godot\Godot*win64.exe).FullName
  $driver = $Part
  $method = if ($driver -eq 'd3d12') { 'forward_plus' } else { 'gl_compatibility' }
  foreach ($m in 'medium', 'fenced', 'tight', 'tighter', 'appcontainer', 'shim') {
    "`n===== Godot, $driver, $m"
    $env:LABEL = "$driver-$m"
    $env:DMM_FENCED = '1'; $mode = $m
    if ($m -eq 'shim') { $env:DMM_FENCED = $null; $env:DMM_MODE = 'tighter'; $mode = 'medium' }
    & $fence $mode 25 "$godot --path D:\godot\project --rendering-method $method --rendering-driver $driver --log-file $reports\godot-$env:LABEL.log"
    "exit $LASTEXITCODE (7 is right)"
    Get-Content "$env:SAVE\report-$env:LABEL.txt" -ErrorAction SilentlyContinue
    "log:"; Get-Content "$reports\godot-$env:LABEL.log" -ErrorAction SilentlyContinue | Where-Object { $_.Trim() } | Select-Object -Last 14
    if ($LASTEXITCODE -ne 7) { Get-Process Godot* | Stop-Process -Force }
  }
}
Stop-Process $victim
