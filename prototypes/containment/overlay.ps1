# Looks at the two things that broke with the real game: Steam's overlay and the crash reporter.
$ErrorActionPreference = 'Continue'; $PSStyle.OutputRendering = 'PlainText'
$game = 'D:\lib\Defilade'; $trial = 'D:\Fence trial'; $steam = 'C:\Program Files (x86)\Steam'
$env:DMM_TRIAL_STEAM = $steam; $env:REAL_HOME = $env:USERPROFILE
for ($i = 0; $i -lt 60; $i++) {
  & D:\tools\probe.exe D:\reports\wait.txt steam
  if (Select-String 'talk to Steam: YES' D:\reports\wait.txt -Quiet) { break }
  Start-Sleep 5
}
dir $steam -Filter *overlay* | Format-Table Name, Length
"names in the overlay's files"
foreach ($f in 'GameOverlayRenderer64.dll', 'gameoverlayui64.exe', 'gameoverlayui.exe', 'gameoverlayui.dll') {
  if (Test-Path "$steam\$f") {
    $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$steam\$f"))
    [regex]::Matches($text, '[\x20-\x7e]{6,200}').Value | Select-String 'Stream|Mutex|Shared|Local\\|Global\\|-steampid|-pid|_%|Overlay.*Event|Overlay.*Mem' | Select-Object -Unique -First 70 | ForEach-Object { "$f`: $_" }
  }
}
function Round($label, $letter) {
  "`n===== $label"
  Remove-Item "$trial\Send this.txt" -ErrorAction SilentlyContinue
  $env:LABEL = $label
  (@($letter) + @('y') * 8 + 'a note') -join "`r`n" | Set-Content D:\reports\answers.txt
  $p = Start-Process "$trial\Fence trial.exe" $game -RedirectStandardInput D:\reports\answers.txt -RedirectStandardOutput D:\reports\out.txt -PassThru
  $ui = $null; $seen = @()
  for ($i = 0; $i -lt 60 -and -not $p.HasExited; $i++) {
    Start-Sleep 1
    $g = Get-Process Defilade -ErrorAction SilentlyContinue | Select-Object -First 1
    Get-CimInstance Win32_Process -Filter "Name like 'gameoverlayui%'" | ForEach-Object { $l = "$($_.ProcessId) by $($_.ParentProcessId): $($_.CommandLine)"; if ($seen -notcontains $l) { $seen += $l } }
    if ($g -and -not $ui -and $i -ge 4) {
      $exe = (Get-ChildItem $steam -Filter gameoverlayui*.exe | Sort-Object Name -Descending | Select-Object -First 1).FullName
      $steamId = (Get-Process steam | Select-Object -First 1).Id
      "starting $exe for $($g.Id)"
      $ui = Start-Process $exe "-pid $($g.Id) -steampid $steamId -manuallyclearframes 0 -gameid 5246700" -PassThru
    }
  }
  "overlay programs Steam started: $($seen -join '; ')"
  if ($ui) { "overlay program ended: $($ui.HasExited)"; $ui | Stop-Process -Force -ErrorAction SilentlyContinue }
  if (-not $p.HasExited) { 'STILL RUNNING'; Get-Process Defilade, trial, 'Fence trial', crashpad_handler -ErrorAction SilentlyContinue | Stop-Process -Force; $p | Stop-Process -Force }
  Get-Content "$trial\Send this.txt" | Where-Object { $_ -and $_ -notmatch '^Did|^(need|stop|info) ' } | Select-Object -First 420
  "crash dumps: $((Get-ChildItem "$trial\trial\data" -Recurse -Include *.dmp -ErrorAction SilentlyContinue).FullName)"
  Get-ChildItem "$trial\trial\data" -Recurse -Filter *.dmp -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction Continue
}
$env:STAY = '15'
Round 'open' 'a'
$env:DMM_TRIAL_NO_FIX = '1'
Round 'fenced, without the fix' 'b'
$env:DMM_TRIAL_NO_FIX = $null
Round 'fenced' 'b'
$env:STAY = '0'; $env:CRASH = '1'
Round 'crash, open' 'a'
$env:DMM_TRIAL_NO_FIX = '1'
Round 'crash, fenced, without the fix' 'b'
$env:DMM_TRIAL_NO_FIX = $null
Round 'crash, fenced' 'b'
