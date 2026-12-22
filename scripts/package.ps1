# Dựng bản phát hành vào dist\MayBooth: chép cả thư mục này sang máy Windows khác là chạy.
# Đổi nơi xuất: package.ps1 -Name MayBooth-moi
param([string]$Name = 'MayBooth')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Push-Location $root
try {
    $env:PB_BUILD_DATE = Get-Date -Format 'dd.MM.yyyy' # hiện ở Cài đặt > Thông tin
    cargo build --release -p photobooth
    if ($LASTEXITCODE -ne 0) { throw 'Biên dịch lỗi' }
    $out = Join-Path $root "dist\$Name"
    # App đang mở từ thư mục này thì dừng lại, không xoá tài nguyên nó đang dùng.
    $running = Get-Process MayBooth -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$out\*" }
    if ($running) { throw "Hãy đóng Mây Booth đang mở từ $out rồi chạy lại." }
    if (Test-Path $out) { Remove-Item $out -Recurse -Force }
    New-Item -ItemType Directory -Force "$out\assets" | Out-Null
    Copy-Item 'target\release\photobooth.exe' "$out\MayBooth.exe"
    foreach ($d in 'models', 'frames', 'stickers', 'ar', 'poses', 'fonts') { Copy-Item "assets\$d" "$out\assets\$d" -Recurse }
    Copy-Item 'runtime' "$out\runtime" -Recurse
    # Thư viện Visual C++ mà onnxruntime.dll cần: máy mới cài Windows có thể chưa có.
    Copy-Item 'installer\vc\*.dll' $out
    Copy-Item 'THIRD-PARTY.txt' $out # tạo bằng notices.ps1
    $mb = (Get-ChildItem $out -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
    'Xong: {0} ({1:N0} MB)' -f $out, $mb
} finally { Pop-Location }
