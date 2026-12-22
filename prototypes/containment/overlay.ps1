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
# With a person signed in, Steam holds this for as long as it runs. Only they may open it.
$me = [Security.Principal.WindowsIdentity]::GetCurrent().User
Add-Type -Namespace W -Name K -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct SA { public int n; public IntPtr sd; public int inherit; }
[DllImport("advapi32", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool ConvertStringSecurityDescriptorToSecurityDescriptorW(string s, int r, out IntPtr sd, IntPtr n);
[DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateMutexW(ref SA a, bool own, string n);
[DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateEventW(ref SA a, bool manual, bool set, string n);
[DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateFileMappingW(IntPtr f, ref SA a, int p, int hi, int lo, string n);
public static string Make(string sddl) {
  var a = new SA(); a.n = Marshal.SizeOf(a);
  ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, 1, out a.sd, IntPtr.Zero);
  string b = "GameOverlayRender_PIDStream_";
  return CreateMutexW(ref a, false, b + "mutex-IPCWrapper") + " " + CreateEventW(ref a, false, false, b + "avail-IPCWrapper") + " " +
    CreateEventW(ref a, false, false, b + "written-IPCWrapper") + " " + CreateFileMappingW(new IntPtr(-1), ref a, 4, 0, 1 << 20, b + "mem-IPCWrapper");
}
'@
$made = [W.K]::Make("D:(A;;GA;;;$me)")
$mutex = [Threading.Mutex]::OpenExisting('GameOverlayRender_PIDStream_mutex-IPCWrapper')
function Steam-Mutex { "Steam's mutex: $([Threading.ThreadingAclExtensions]::GetAccessControl($mutex).GetSecurityDescriptorSddlForm('Access'))" }
"made them: $made"; Steam-Mutex

# Where the graphics driver would look for its folder.
$old = $env:USERPROFILE; $env:USERPROFILE = 'D:\reports\home'; mkdir D:\reports\home\AppData\LocalLow -Force | Out-Null
& pwsh -NoProfile -Command {
  Add-Type -Name F -Namespace W -MemberDefinition '[DllImport("shell32.dll")] public static extern int SHGetKnownFolderPath(ref System.Guid id, uint flags, System.IntPtr token, out System.IntPtr path);'
  foreach ($id in 'A520A1A4-1780-4FF6-BD18-167343C5AF16', 'F1B32785-6FBA-4FCF-9D55-7B8E7F157091') {
    $g = [Guid]$id; $p = [IntPtr]::Zero; $r = [W.F]::SHGetKnownFolderPath([ref]$g, 0, [IntPtr]::Zero, [ref]$p)
    "known folder $r $([Runtime.InteropServices.Marshal]::PtrToStringUni($p))"
  }
}
$env:USERPROFILE = $old
function Round($label, $letter, $most = 60) {
  "`n===== $label"
  Remove-Item "$trial\Send this.txt" -ErrorAction SilentlyContinue
  $env:LABEL = $label
  (@($letter) + @('y') * 8 + 'a note') -join "`r`n" | Set-Content D:\reports\answers.txt
  $p = Start-Process "$trial\Fence trial.exe" $game -RedirectStandardInput D:\reports\answers.txt -RedirectStandardOutput D:\reports\out.txt -PassThru
  $ui = $null; $seen = @()
  for ($i = 0; $i -lt $most -and -not $p.HasExited; $i++) {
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
  Get-Content "$trial\Send this.txt" | Where-Object { $_ -and $_ -notmatch '^Did|^(need|stop|info) ' } | Select-Object -First 700
  Steam-Mutex
  "kept: $((Get-ChildItem "$trial\Crash reports" -ErrorAction SilentlyContinue).Name)"
  "crash dumps: $((Get-ChildItem "$trial\trial\data" -Recurse -Include *.dmp -ErrorAction SilentlyContinue).FullName)"
  Get-ChildItem "$trial\trial\data" -Recurse -Filter *.dmp -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction Continue
}
$env:STAY = '15'
Round 'open' 'a'
# Closing the game, with this library unloaded on the way and without.
$env:STAY = '3'
$env:DMM_TRIAL_NO_STAY = '1'; $env:DMM_TRIAL_OFTEN = '1'
1..4 | ForEach-Object { Round "closing $_, unloaded" 'b watch' }
$env:DMM_TRIAL_NO_STAY = $null
1..4 | ForEach-Object { Round "closing $_, staying" 'b watch' }
$env:DMM_TRIAL_OFTEN = $null
$env:STAY = '15'
$env:DMM_TRIAL_NO_FIX = '1'
Round 'fenced, without the fix' 'b'
$env:DMM_TRIAL_NO_FIX = $null
Round 'fenced' 'b'
# Like a slow PC: the first picture comes long after the overlay is ready.
# At 75 seconds both connected at once.
$env:STAY = '15'; $env:DMM_TRIAL_HOLD = '20'
Round 'fenced, slow start' 'b slow' 120
$env:STAY = '30'; $env:DMM_TRIAL_BREAK = '1'
Round 'damaged memory, open' 'a'
Round 'damaged memory, open, watched' 'a watch'
Round 'damaged memory, fenced, watched' 'b watch'
$env:DMM_TRIAL_BREAK = $null
$env:STAY = '0'; $env:CRASH = '1'
Round 'crash, open' 'a'
$env:DMM_TRIAL_NO_FIX = '1'
Round 'crash, fenced, without the fix' 'b'
$env:DMM_TRIAL_NO_FIX = $null
Round 'crash, fenced' 'b'
