@echo off
rem 双击启动：构建产物缺失时先构建，然后打开桌面外壳
setlocal
set "ROOT=%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\run.ps1" %*
if errorlevel 1 pause
