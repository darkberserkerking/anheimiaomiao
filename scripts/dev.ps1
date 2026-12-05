# 开发模式：先起回环桥，再起 Vite 热更新（默认 http://localhost:5173）
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\dev.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    $env:ANHEI_HOME = $root

    $bridge = Join-Path $root 'target\debug\anhei-bridge.exe'
    if (-not (Test-Path $bridge)) {
        $bridge = Join-Path $root 'target\release\anhei-bridge.exe'
    }
    if (Test-Path $bridge) {
        Write-Host "启动回环桥：$bridge"
        Start-Process -FilePath $bridge -WorkingDirectory $root -WindowStyle Minimized
        Start-Sleep -Seconds 1
    } else {
        Write-Warning '未找到 anhei-bridge.exe，界面会显示“未连接”；先执行 cargo build -p anhei-bridge'
    }

    Push-Location frontend
    try {
        if (-not (Test-Path 'node_modules')) { npm install --no-audit --no-fund }
        Write-Host '启动 Vite：http://localhost:5173'
        npm run dev
    } finally {
        Pop-Location
    }
} finally {
    Get-Process anhei-bridge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Pop-Location
}
