if ($ExecutionContext.SessionState.LanguageMode -eq 'FullLanguage' -and -not (Test-Path variable:global:__tez)) {
  $global:__tez = @{ Prompt = $function:prompt; ReadLine = $null; Ran = $false; E = [string][char]27; Z = [string][char]27 + '\' }
  function global:prompt {
    $failed = [int]!$global:?
    Set-StrictMode -Off
    $t = $global:__tez
    $s = ''
    if ($t.Ran) { $t.Ran = $false; $s += $t.E + ']133;D;' + $failed + $t.Z }
    $s += $t.E + ']133;A' + $t.Z
    if ($pwd.Provider.Name -eq 'FileSystem') { $s += $t.E + ']9;9;' + $pwd.ProviderPath + $t.Z }
    Write-Host -NoNewline $s
    if ($failed) { Write-Error 'x' -ErrorAction Ignore }
    [string]($t.Prompt.Invoke()) + $t.E + ']133;B' + $t.Z
  }
  if (Get-Module -Name PSReadLine) {
    $global:__tez.ReadLine = $function:PSConsoleHostReadLine
    function global:PSConsoleHostReadLine {
      $line = [string]($global:__tez.ReadLine.Invoke())
      if ($line.Trim()) {
        $t = $global:__tez
        $t.Ran = $true
        $text = ''
        if ($line.Length -lt 16000) { $text = [Uri]::EscapeDataString($line) }
        [Console]::Write($t.E + ']133;C;cmdline_url=' + $text + $t.Z)
      }
      $line
    }
  }
}
