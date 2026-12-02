# Launch the inspector and capture clean screenshots using PrintWindow
# (renders the window's own pixels, immune to overlap bleed).
$exe = "C:\Development\MCPEdge\src-tauri\target\debug\mcpedge-inspector.exe"
$outDir = "C:\Development\MCPEdge\docs\screenshots"
New-Item -ItemType Directory -Force $outDir | Out-Null
Get-Process mcpedge-inspector -ErrorAction SilentlyContinue | Stop-Process -Force

$proc = Start-Process $exe -PassThru
$hwnd = $null
for ($i = 0; $i -lt 30; $i++) {
    Start-Sleep 1
    $proc.Refresh()
    if ($proc.MainWindowHandle -ne 0) { $hwnd = $proc.MainWindowHandle; break }
}
if ($hwnd -eq $null) { Write-Host "window never appeared"; exit 1 }
Start-Sleep 10

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class WinCap {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, int e);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
$script:rect = New-Object WinCap+RECT
[WinCap]::GetWindowRect($hwnd, [ref]$script:rect) | Out-Null

function Capture($path) {
    $w = $script:rect.Right - $script:rect.Left
    $h = $script:rect.Bottom - $script:rect.Top
    $bmp = New-Object System.Drawing.Bitmap $w, $h
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc()
    [WinCap]::PrintWindow($hwnd, $hdc, 2) | Out-Null   # PW_RENDERFULLCONTENT
    $g.ReleaseHdc($hdc)
    $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Host "saved $path (${w}x${h})"
}

Capture "$outDir\inspector-live.png"

# the build used for captures auto-invokes runCrash() shortly after load
# (see TEMP-SHOT-ONLY marker in ui/dist/index.html), so no synthetic click.
Start-Sleep 4
Capture "$outDir\inspector-crash.png"

Stop-Process -Id $proc.Id -Force
Write-Host "done"
