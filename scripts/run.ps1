# 启动脚本：构建产物存在时直接启动，否则先构建
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\run.ps1 [--no-bridge] [--port 17891]

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $desktop = Join-Path $root 'target\release\anhei-desktop.exe'
    $dist = Join-Path $root 'frontend\dist\index.html'
    if (-not (Test-Path $desktop) -or -not (Test-Path $dist)) {
        Write-Host '未找到构建产物，先执行构建...'
        & (Join-Path $PSScriptRoot 'build.ps1')
        if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne $null) { throw "构建失败（exit $LASTEXITCODE）" }
    }

    Write-Host '启动暗黑喵喵...'
    & $desktop @args
} finally {
    Pop-Location
}
