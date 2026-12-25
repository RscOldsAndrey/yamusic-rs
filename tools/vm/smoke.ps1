# Смок-замер релизного exe под Windows: запуск, сэмплинг PrivateBytes/CPU каждые 0,5 с,
# скриншоты, итог в CSV/лог. Лог по умолчанию пишется на общую virtiofs-папку (наружу ВМ).
# Пример: powershell -ExecutionPolicy Bypass -File smoke.ps1 -Exe Y:\yamusic-rs\target\release\yamusic-rs.exe
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [int]$DurationSec = 60,
    [double]$IntervalSec = 0.5,
    [int]$ShotEverySec = 10,
    # _smoke кладём выше корня репозитория: артефакты не должны попадать в git
    [string]$OutDir = (Join-Path $PSScriptRoot "..\..\..\_smoke\smoke-$(Get-Date -Format 'yyyyMMdd-HHmmss')")
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
# CopyFromScreen на не-DPI-aware процессе срезает экран: повышаем осведомлённость до снятия
Add-Type -Namespace Win32 -Name Dpi -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
[Win32.Dpi]::SetProcessDPIAware() | Out-Null

if (-not (Test-Path $Exe)) { throw "Не найден exe: $Exe" }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$csv = Join-Path $OutDir 'samples.csv'
$log = Join-Path $OutDir 'smoke.log'
"exe=$Exe start=$(Get-Date -Format s) interval=$IntervalSec duration=${DurationSec}s" | Set-Content $log

function Write-Log([string]$m) {
    "$(Get-Date -Format HH:mm:ss.fff) $m" | Tee-Object -FilePath $log -Append
}

function Save-Shot([string]$path) {
    $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap($vs.Width, $vs.Height)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($vs.X, $vs.Y, 0, 0, $bmp.Size)
    $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

$proc = Start-Process -FilePath $Exe -PassThru
Write-Log "запущен pid=$($proc.Id)"
Save-Shot (Join-Path $OutDir 'shot-000-start.png')

'UtcTime,SecFromStart,PrivateMB,WorkingSetMB,CpuPercent' | Set-Content $csv
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$nextShot = $ShotEverySec
$samples = New-Object System.Collections.Generic.List[object]
$prevCpu = $null
$prevWall = $null
# vCPU хоста-гостя может отличаться: процент считаем от того, что видит гость
$cores = [Environment]::ProcessorCount

while ($sw.Elapsed.TotalSeconds -lt $DurationSec) {
    Start-Sleep -Milliseconds ([int]($IntervalSec * 1000))
    $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
    if (-not $p) { Write-Log 'процесс завершился раньше окна замера'; break }

    $t = $sw.Elapsed.TotalSeconds
    $cpu = ''
    if ($null -ne $prevCpu) {
        $dWall = $t - $prevWall
        $dCpu = ($p.TotalProcessorTime - $prevCpu).TotalSeconds
        $cpu = [math]::Round(100.0 * $dCpu / ($dWall * $cores), 2)
    }
    $prevCpu = $p.TotalProcessorTime
    $prevWall = $t
    $row = [pscustomobject]@{
        UtcTime       = (Get-Date).ToUniversalTime().ToString('o')
        SecFromStart  = [math]::Round($t, 1)
        PrivateMB     = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
        WorkingSetMB  = [math]::Round($p.WorkingSet64 / 1MB, 1)
        CpuPercent    = $cpu
    }
    $samples.Add($row)
    $row | Export-Csv $csv -Append -NoTypeInformation

    if ($t -ge $nextShot) {
        Save-Shot (Join-Path $OutDir ("shot-{0:d3}.png" -f [int]$nextShot))
        $nextShot += $ShotEverySec
    }
}

$p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
if ($p) {
    $p.CloseMainWindow() | Out-Null
    if (-not $p.WaitForExit(10000)) { $p.Kill(); Write-Log 'не закрылось окном — убит' }
    else { Write-Log 'закрыт штатно' }
}
Save-Shot (Join-Path $OutDir 'shot-end.png')

# Итог по PrivateBytes — база сравнения 64 МБ из плана (отклонение >20% — блокер)
$peak = ($samples | Measure-Object PrivateMB -Maximum).Maximum
$avg  = ($samples | Measure-Object PrivateMB -Average).Average
$tail = $samples | Where-Object { $_.SecFromStart -ge 10 }
$tailAvg = if ($tail) { ($tail | Measure-Object PrivateMB -Average).Average } else { $avg }
$cpuAvg = ($samples | Where-Object { $_.CpuPercent -ne '' } | Measure-Object CpuPercent -Average).Average
$summary = "PrivateMB peak=$peak avg=$([math]::Round($avg,1)) tail10s=$([math]::Round($tailAvg,1)); CpuPercent avg=$([math]::Round($cpuAvg,2)); samples=$($samples.Count)"
Write-Log $summary
Write-Log "готово: $OutDir"
