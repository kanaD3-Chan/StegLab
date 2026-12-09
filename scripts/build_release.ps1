param(
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

function Invoke-Checked {
    param([string]$Title, [scriptblock]$Action)
    Write-Host ""
    Write-Host "==> $Title" -ForegroundColor Cyan
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "$Title 失败（退出码 $LASTEXITCODE）"
    }
}

if (-not $SkipTests) {
    Invoke-Checked "cargo test --workspace" { cargo test --workspace }
}
Invoke-Checked "cargo build --release --workspace" { cargo build --release --workspace }

$Gui = Join-Path $Root "target\release\steg-gui.exe"
$Cli = Join-Path $Root "target\release\steg-cli.exe"
if (-not (Test-Path $Gui)) { throw "未找到 $Gui" }
if (-not (Test-Path $Cli)) { throw "未找到 $Cli" }

$Dist = Join-Path $Root "dist"
$Stage = Join-Path $Dist "StegLab"
$Zip = Join-Path $Dist "StegLab.zip"

if (Test-Path $Stage) { Remove-Item $Stage -Recurse -Force }
New-Item -ItemType Directory -Path $Stage | Out-Null
New-Item -ItemType Directory -Path (Join-Path $Stage "docs") | Out-Null

Copy-Item $Gui (Join-Path $Stage "steg-gui.exe") -Force
Copy-Item $Cli (Join-Path $Stage "steg-cli.exe") -Force
Copy-Item (Join-Path $Root "README.md") (Join-Path $Stage "README.md") -Force
Copy-Item (Join-Path $Root "docs\STEGO_CTF_GUIDE.md") (Join-Path $Stage "docs\STEGO_CTF_GUIDE.md") -Force

if (Test-Path $Zip) { Remove-Item $Zip -Force }
Compress-Archive -Path (Join-Path $Stage "*") -DestinationPath $Zip -CompressionLevel Optimal

$Size = [math]::Round((Get-Item $Zip).Length / 1MB, 2)
Write-Host ""
Write-Host "构建完成：" -ForegroundColor Green
Write-Host ("  文件夹：{0}" -f $Stage)
Write-Host ("  压缩包：{0}  ({1} MB)" -f $Zip, $Size)
Write-Host "学生直接双击 dist\StegLab\steg-gui.exe 即可启动。" -ForegroundColor Yellow
