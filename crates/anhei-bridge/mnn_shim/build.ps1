# 构建 anhei_mnn_shim.dll
#
# 依赖：MSVC C++ 工具链（VS Build Tools）+ Python 3。
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File build.ps1 `
#     -MnnDll "C:\path\to\MNN.dll" -OutDir "C:\...\runtime\mnn"
param(
    [Parameter(Mandatory = $true)][string]$MnnDll,
    [string]$OutDir = (Join-Path $PSScriptRoot "..\..\..\runtime\mnn"),
    [string]$VcVars = "",
    [string]$IncludeDir = ""
)

$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
if (-not $IncludeDir) { $IncludeDir = Join-Path $here "include" }
$work = Join-Path $env:TEMP "anhei-mnn-shim-build"
New-Item -ItemType Directory -Force $work | Out-Null
New-Item -ItemType Directory -Force $OutDir | Out-Null

if (-not (Test-Path $MnnDll)) {
    throw "找不到 MNN.dll：$MnnDll"
}

if (-not $VcVars) {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $installation = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($installation) {
            $candidate = Join-Path $installation "VC\Auxiliary\Build\vcvars64.bat"
            if (Test-Path $candidate) { $VcVars = $candidate }
        }
    }
}
if (-not $VcVars -or -not (Test-Path $VcVars)) {
    throw "找不到 vcvars64.bat，请用 -VcVars 显式指定"
}

$python = (Get-Command python -ErrorAction SilentlyContinue)
if (-not $python) { $python = (Get-Command py -ErrorAction SilentlyContinue) }
if (-not $python) { throw "找不到 Python（需要 3.8+）" }
$def = Join-Path $work "MNN.def"
$lib = Join-Path $work "MNN.lib"
& $python.Source (Join-Path $here "gen_def.py") $MnnDll $def
if ($LASTEXITCODE -ne 0) { throw "生成 MNN.def 失败" }

$batch = @(
    "call `"$VcVars`" >nul",
    "cd /d `"$work`"",
    "lib /nologo /def:`"$def`" /machine:x64 /out:`"$lib`"",
    "cl /nologo /LD /EHsc /std:c++17 /I`"$IncludeDir`" `"$here\shim.cpp`" `"$lib`" /Fe:`"$here\anhei_mnn_shim.dll`" /link /MACHINE:X64"
) -join " && "
cmd /c $batch
if ($LASTEXITCODE -ne 0) { throw "编译 shim 失败（exit $LASTEXITCODE）" }

Copy-Item (Join-Path $here "anhei_mnn_shim.dll") $OutDir -Force
Copy-Item $MnnDll $OutDir -Force
Write-Host "已生成：$(Join-Path $OutDir 'anhei_mnn_shim.dll')"
Write-Host "已复制：$(Join-Path $OutDir 'MNN.dll')"
Write-Host "还需要把 PP-OCRv6 的 det/rec 模型与 dict 放进：$OutDir"
