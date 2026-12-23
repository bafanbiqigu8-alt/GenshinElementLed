#requires -Version 7
<#
.SYNOPSIS
  一键构建「原神元素灯效」胡桃插件：
    1) dotnet 编译插件 GenshinElementLed.dll（引用本机胡桃的 Snap.Hutao.Remastered.dll）
    2) rustc 编译注入模块 GenshinElementLedHook.dll
    3) 打包成 dist\GenshinElementLed.hutao（manifest.json + 插件 DLL + icon.png + inject\*.dll）

.USAGE
  pwsh -File D:\GenshinElementLed\HutaoPlugin\build.ps1            # 只构建
  pwsh -File D:\GenshinElementLed\HutaoPlugin\build.ps1 -Install   # 构建并复制到胡桃插件目录
#>
param(
    [switch]$Install
)

$ErrorActionPreference = "Stop"
$Root = $PSScriptRoot
$OutPlugin = Join-Path $Root "out\plugin"
$OutNative = Join-Path $Root "out\native"
$Stage = Join-Path $Root "dist\stage"
$Dist = Join-Path $Root "dist"
$Dotnet = Join-Path $Root ".dotnet\dotnet.exe"
if (-not (Test-Path $Dotnet)) { $Dotnet = "dotnet" }

# --- 1. C# 插件 ---
$env:DOTNET_CLI_TELEMETRY_OPTOUT = "1"
$env:DOTNET_NOLOGO = "1"
$env:DOTNET_ROOT = Join-Path $Root ".dotnet"
Write-Host "[1/3] 编译 C# 插件 ..."
& $Dotnet build (Join-Path $Root "GenshinElementLed.Plugin\GenshinElementLed.Plugin.csproj") -c Release -o $OutPlugin -v q --nologo | Out-Null
if ($LASTEXITCODE -ne 0) { throw "dotnet build 失败" }
if (-not (Test-Path (Join-Path $OutPlugin "GenshinElementLed.dll"))) { throw "未找到 GenshinElementLed.dll" }

# --- 2. 原生注入模块（含内嵌模板 + 检测器 + DualSense 灯控） ---
Write-Host "[2/3] 编译原生注入模块 (Rust/cargo) ..."
$rustup = (Get-Command rustup -ErrorAction SilentlyContinue)
if (-not $rustup) { throw "未找到 rustup，无法编译原生模块" }
$toolchain = (& rustup toolchain list | Select-String -Pattern "windows-gnu" | Select-Object -First 1).ToString().Split(" ")[0].Trim()
Push-Location (Join-Path $Root "native")
New-Item -ItemType Directory -Force -Path $OutNative | Out-Null
& rustup run $toolchain cargo build --release --lib
if ($LASTEXITCODE -ne 0) { Pop-Location; throw "cargo build 失败" }
Copy-Item (Join-Path $Root "native\target\release\genshin_element_led_hook.dll") (Join-Path $OutNative "GenshinElementLedHook.dll") -Force
Pop-Location

# --- 3. 打包 ---
Write-Host "[3/3] 打包 .hutao ..."
if (Test-Path $Stage) { Remove-Item $Stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path (Join-Path $Stage "inject") | Out-Null
Copy-Item (Join-Path $Root "manifest.json") (Join-Path $Stage "manifest.json")
Copy-Item (Join-Path $Root "icon.png") (Join-Path $Stage "icon.png")
Copy-Item (Join-Path $OutPlugin "GenshinElementLed.dll") (Join-Path $Stage "GenshinElementLed.dll")
Copy-Item (Join-Path $OutNative "GenshinElementLedHook.dll") (Join-Path $Stage "inject\GenshinElementLedHook.dll")

$hutao = Join-Path $Dist "GenshinElementLed.hutao"
if (Test-Path $hutao) { Remove-Item $hutao -Force }
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($Stage, $hutao, [System.IO.Compression.CompressionLevel]::Optimal, $false)
Write-Host "已生成: $hutao ($([math]::Round((Get-Item $hutao).Length / 1KB, 1)) KB)"

if ($Install) {
    $pluginsDir = Join-Path $env:LOCALAPPDATA "SnapHutaoRemastered\Plugins"
    New-Item -ItemType Directory -Force -Path $pluginsDir | Out-Null
    $target = Join-Path $pluginsDir "GenshinElementLed.hutao"
    Copy-Item $hutao $target -Force
    Write-Host "已安装到: $target（重启胡桃工具箱后生效）"
}