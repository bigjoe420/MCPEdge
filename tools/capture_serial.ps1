# Capture a serial session for a new fixture (Windows)
# Usage: powershell -File tools/capture_serial.ps1 -Port COM3 -Baud 115200 -Seconds 30 -Out tests/fixtures/my_capture.log
param(
    [Parameter(Mandatory = $true)][string]$Port,
    [int]$Baud = 115200,
    [int]$Seconds = 30,
    [Parameter(Mandatory = $true)][string]$Out
)
$portObj = New-Object System.IO.Ports.SerialPort $Port, $Baud
$portObj.ReadTimeout = 1000
$portObj.Open()
$deadline = (Get-Date).AddSeconds($Seconds)
$lines = New-Object System.Collections.Generic.List[string]
while ((Get-Date) -lt $deadline) {
    try { $line = $portObj.ReadLine(); $lines.Add($line.TrimEnd()) } catch {}
}
$portObj.Close()
$lines | Out-File -Encoding utf8 $Out
Write-Host "captured $($lines.Count) lines to $Out"
