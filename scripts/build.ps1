# 构建脚本：后端 workspace + 前端静态产物
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) {
        throw '未找到 cargo：请先安装 Rust（https://rustup.rs），或在 PATH 中加入 ~/.cargo/bin'
    }

    Write-Host '[1/3] cargo build --release --workspace'
    cargo build --release --workspace
    if ($LASTEXITCODE -ne 0) { throw "cargo build 失败（exit $LASTEXITCODE）" }

    Push-Location frontend
    try {
        Write-Host '[2/3] npm install'
        if (-not (Test-Path 'node_modules')) {
            npm install --no-audit --no-fund
            if ($LASTEXITCODE -ne 0) { throw "npm install 失败（exit $LASTEXITCODE）" }
        }
        Write-Host '[3/3] npm run build'
        npm run build
        if ($LASTEXITCODE -ne 0) { throw "前端构建失败（exit $LASTEXITCODE）" }
    } finally {
        Pop-Location
    }

    Write-Host ''
    Write-Host '构建完成：'
    Write-Host '  target\release\anhei-desktop.exe   桌面外壳（静态服务 + 拉起回环桥 + 打开浏览器）'
    Write-Host '  target\release\anhei-bridge.exe    本机回环桥（截屏/点击/宏执行）'
    Write-Host '  frontend\dist\                     前端静态产物'
} finally {
    Pop-Location
}
