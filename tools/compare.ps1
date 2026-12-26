# Measures how fast a terminal prints output. Paste this into both terminals;
# the second run shows them side by side. Each test runs 6 times, the first is
# dropped and the median is kept.
function compare {
    $e = [char]27
    $plain = ('Hello world!! 0123456789 ' * 4 + "`r`n") * 20000
    $color = ((31..36 | ForEach-Object { "${e}[${_}mcolored text ${e}[0m" }) -join ' ') + "`r`n"
    $color = $color * 20000
    $tests = [ordered]@{
        'Plain text'  = { [Console]::Out.Write($plain) }
        'Colored text'= { [Console]::Out.Write($color) }
        'Line by line'= { foreach ($i in 1..5000) { [Console]::Out.WriteLine("line $i") } }
    }
    $name = if ($env:TERM_PROGRAM -eq 'Tez') { 'Tez' } elseif ($env:WT_SESSION) { 'WindowsTerminal' } else { 'PowerShell' }
    $file = Join-Path $env:TEMP 'tez-compare.csv'
    $results = @()
    if (Test-Path $file) { $results = @(Import-Csv $file | Where-Object { $_.Terminal -ne $name }) }
    foreach ($t in $tests.Keys) {
        $times = foreach ($n in 1..6) { (Measure-Command $tests[$t]).TotalMilliseconds }
        $median = [int]($times | Select-Object -Skip 1 | Sort-Object)[2]
        $results += [PSCustomObject]@{ Test = $t; Terminal = $name; Ms = $median }
    }
    $results | Export-Csv $file -NoTypeInformation
    $results | Group-Object Test | ForEach-Object {
        $row = [ordered]@{ Test = $_.Name }
        foreach ($s in $_.Group) { $row[$s.Terminal] = "$($s.Ms) ms" }
        [PSCustomObject]$row
    } | Format-Table -AutoSize
}
compare
