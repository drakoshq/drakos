# Proves the Windows installer on a fresh CI machine (release.yml, installer-test).
# Never run this on your own PC: it installs and uninstalls Drakos and rewrites
# your user PATH.
#
# Usage: installer-test.ps1 -Step <name> -Setup <path to *-setup.exe>
# Steps share state through files in $env:RUNNER_TEMP. Prints only paths, exit
# codes and PATH entry counts.
param(
  [Parameter(Mandatory)] [string] $Step,
  [string] $Setup
)
$ErrorActionPreference = 'Stop'

$inst = Join-Path $env:LOCALAPPDATA 'Drakos'
$bin = Join-Path $inst 'bin'
$cli = Join-Path $bin 'drakos.exe'
$state = Join-Path ($env:RUNNER_TEMP ?? [IO.Path]::GetTempPath()) 'installer-test'

function Fail([string] $why) { Write-Host "::error::$why"; exit 1 }
function Check([bool] $ok, [string] $what) {
  if ($ok) { Write-Host "ok: $what" } else { Fail "failed: $what" }
}

# The user PATH as stored: unexpanded, with its registry type.
function Get-UserPath {
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment')
  try {
    $value = $key.GetValue('Path', $null, 'DoNotExpandEnvironmentNames')
    $kind = if ($null -ne $value) { $key.GetValueKind('Path').ToString() } else { 'Missing' }
    [pscustomobject]@{ Value = [string]$value; Kind = $kind }
  } finally { $key.Close() }
}
function Set-UserPath([string] $value) {
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
  try { $key.SetValue('Path', $value, [Microsoft.Win32.RegistryValueKind]::ExpandString) }
  finally { $key.Close() }
}
function Norm([string] $entry) { $entry.TrimEnd('\').ToLowerInvariant() }
function Count-Bin([string] $value) {
  @($value.Split(';') | Where-Object { $_ -and (Norm $_) -eq (Norm $bin) }).Count
}
function Show-Path([string] $label, $p) {
  $n = @($p.Value.Split(';') | Where-Object { $_ }).Count
  Write-Host "$label`: $n entries, $($p.Value.Length) characters, $($p.Kind), bin entries: $(Count-Bin $p.Value)"
}
function Save([string] $name, [string] $value) {
  New-Item -ItemType Directory -Force $state | Out-Null
  [IO.File]::WriteAllText((Join-Path $state $name), $value)
}
function Load([string] $name) { [IO.File]::ReadAllText((Join-Path $state $name)) }

function Install([string[]] $flags) {
  $p = Start-Process -FilePath $Setup -ArgumentList $flags -Wait -PassThru
  Write-Host "installer $($flags -join ' '): exit $($p.ExitCode)"
  Check ($p.ExitCode -eq 0) 'installer exit code 0'
}
function Uninstall {
  $p = Start-Process -FilePath (Join-Path $inst 'uninstall.exe') -ArgumentList '/S' -Wait -PassThru
  Write-Host "uninstall.exe /S: exit $($p.ExitCode)"
  # It hands off to a copy of itself in the temp folder and returns at once:
  # wait for that copy to remove the install folder.
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ((Test-Path $inst) -and $sw.Elapsed.TotalSeconds -lt 120) { Start-Sleep -Milliseconds 500 }
  Write-Host "install folder gone after $([int]$sw.Elapsed.TotalSeconds) s: $(-not (Test-Path $inst))"
  Check (-not (Test-Path $inst)) 'install folder removed'
}
function PathStatus {
  & $cli path status | Out-Null
  $LASTEXITCODE
}

Write-Host "install folder: $inst"
switch ($Step) {
  'silent-install' {
    $before = Get-UserPath
    Save 'original-path' $before.Value
    Save 'original-kind' $before.Kind
    Show-Path 'user PATH before' $before
    Install @('/S')
    Check (Test-Path (Join-Path $inst 'drakos-app.exe')) 'drakos-app.exe installed'
    Check (Test-Path $cli) 'bin\drakos.exe installed'
    $version = & $cli --version
    Write-Host "drakos --version: exit $LASTEXITCODE, $version"
    Check ($LASTEXITCODE -eq 0) 'drakos --version runs'
    $code = PathStatus
    Write-Host "drakos path status: exit $code"
    Check ($code -eq 1) 'path status exits 1 (not on PATH)'
    $after = Get-UserPath
    Show-Path 'user PATH after' $after
    Check ((Count-Bin $after.Value) -eq 0) 'user PATH has no bin entry'
    Check ($after.Value -ceq $before.Value) 'user PATH unchanged'
  }
  'launch' {
    # WebView2 ignores WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS in an elevated
    # process, and the runner is elevated: run this at medium integrity (gsudo),
    # where a debug build does open the port (the e2e suite relies on it).
    $level = if ((whoami /groups | Out-String) -match '(\w+) Mandatory Level') { $Matches[1] } else { 'unknown' }
    Write-Host "integrity: $level"
    Check ($level -eq 'Medium') 'running at medium integrity'
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9333'
    $app = Start-Process -FilePath (Join-Path $inst 'drakos-app.exe') -PassThru
    $sw = [Diagnostics.Stopwatch]::StartNew()
    do { Start-Sleep -Milliseconds 500; & $cli status *> $null } until ($LASTEXITCODE -eq 0 -or $app.HasExited -or $sw.Elapsed.TotalSeconds -gt 60)
    $line = & $cli status
    Write-Host "drakos status after $([int]$sw.Elapsed.TotalSeconds) s: exit $LASTEXITCODE, $line"
    Check ($LASTEXITCODE -eq 0) 'the installed app answers drakos status'
    # Give WebView2 time to open a port it was asked for.
    Start-Sleep -Seconds 5
    $listen = @(Get-NetTCPConnection -LocalPort 9333 -State Listen -ErrorAction SilentlyContinue)
    Write-Host "listeners on 9333: $($listen.Count)"
    Check ($listen.Count -eq 0) 'nothing listens on 9333'
    Get-Process drakos-app -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 3
    Check (-not (Get-Process drakos-app -ErrorAction SilentlyContinue)) 'app stopped'
  }
  'silent-uninstall' {
    Uninstall
    $after = Get-UserPath
    Show-Path 'user PATH after' $after
    Check ($after.Value -ceq (Load 'original-path')) 'user PATH unchanged'
  }
  'install-addtopath' {
    $orig = Load 'original-path'
    $sep = if ($orig -eq '' -or $orig.EndsWith(';')) { '' } else { ';' }
    $seeded = "$orig$sep%USERPROFILE%\x"
    Set-UserPath $seeded
    Save 'seeded-path' $seeded
    Show-Path 'seeded user PATH' (Get-UserPath)
    Install @('/S', '/ADDTOPATH')
    $after = Get-UserPath
    Show-Path 'user PATH after' $after
    Check ((Count-Bin $after.Value) -eq 1) 'user PATH has the bin folder once'
    Check ($after.Kind -eq 'ExpandString') 'still REG_EXPAND_SZ'
    Check ($after.Value.Split(';') -ccontains '%USERPROFILE%\x') 'seeded %USERPROFILE%\x entry still unexpanded'
    Check ($after.Value -ceq "$seeded;$bin") 'every other entry intact, bin folder appended'
    $code = PathStatus
    Write-Host "drakos path status: exit $code"
    Check ($code -eq 0) 'path status exits 0'
    # A new process with PATH rebuilt from the registry finds drakos by name.
    $found = pwsh -NoProfile -Command '$env:Path = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [Environment]::GetEnvironmentVariable("Path", "User"); where.exe drakos; exit $LASTEXITCODE'
    Write-Host "where.exe drakos: exit $LASTEXITCODE, $found"
    Check ($LASTEXITCODE -eq 0 -and @($found)[0] -eq $cli) 'where.exe finds bin\drakos.exe'
  }
  'update' {
    $before = Get-UserPath
    Install @('/S', '/UPDATE')
    $after = Get-UserPath
    Show-Path 'user PATH after' $after
    Check ($after.Value -ceq $before.Value -and $after.Kind -eq $before.Kind) 'user PATH unchanged'
    Check ((Count-Bin $after.Value) -eq 1) 'no duplicate bin entry'
  }
  'long-path' {
    # Without our entry, and well past NSIS's 1024-character strings.
    $base = Load 'seeded-path'
    $extra = 1..120 | ForEach-Object { 'C:\drakos-ci\long\folder-{0:d4}' -f $_ }
    $long = $base + ';' + ($extra -join ';')
    Set-UserPath $long
    Save 'long-path' $long
    Show-Path 'long user PATH' (Get-UserPath)
    Check ($long.Length -gt 2000) 'user PATH over 2,000 characters'
    Check ((PathStatus) -eq 1) 'bin folder not on PATH before install'
    Install @('/S', '/ADDTOPATH')
    $after = Get-UserPath
    Show-Path 'user PATH after' $after
    Check ($after.Kind -eq 'ExpandString') 'still REG_EXPAND_SZ'
    Check ($after.Value -ceq "$long;$bin") 'nothing lost, bin folder appended'
  }
  'final-uninstall' {
    Uninstall
    $after = Get-UserPath
    Show-Path 'user PATH after' $after
    Check ((Count-Bin $after.Value) -eq 0) 'bin entry removed'
    Check ($after.Kind -eq 'ExpandString') 'still REG_EXPAND_SZ'
    Check ($after.Value -ceq (Load 'long-path')) 'every other entry intact'
  }
  default { Fail "unknown step $Step" }
}

# Every check above exits on failure; a native command's last exit code (such
# as path status answering 1) must not become the step's.
exit 0
