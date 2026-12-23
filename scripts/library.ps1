# Kiểm tra và ký thư viện hiệu ứng (library\). Chạy sau khi thêm, sửa hoặc xoá hiệu ứng, rồi commit và push là app thấy.
# Cách viết từng loại hiệu ứng: docs\ASSETS.md, mục "Thư viện hiệu ứng"
#   library.ps1 -Check   chỉ kiểm tra, không cần khoá ký (dành cho người đóng góp)
param([switch]$Check, [string]$Root, [string]$KeyFile = "$env:USERPROFILE\.maybooth\release.key")
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
if (-not $Root) { $Root = $repo }
. "$PSScriptRoot\key.ps1"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
if ($Check) {
    Push-Location $repo
    try { cargo run --release --quiet -p pb-engine --example library -- $Root } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw 'Thư viện chưa đạt, xem các dòng LỖI ở trên' }
    return
}
$blob = Read-Key
$public = (Get-Content "$repo\crates\pb-engine\src\update.pub" -Raw).Trim()
$mine = Get-Public $blob
if ($mine -ne $public -and $Root -eq $repo) { throw 'Khoá ký không khớp với update.pub: app sẽ từ chối thư viện này' }
$tmp = Join-Path ([IO.Path]::GetTempPath()) "maybooth-library-$PID.json"
Push-Location $repo
try {
    cargo run --release --quiet -p pb-engine --example library -- $Root $tmp $mine
    if ($LASTEXITCODE -ne 0) { throw 'Thư viện chưa đạt, xem các dòng LỖI ở trên' }
    if (Test-Path $tmp) {
        Write-Signed ([IO.File]::ReadAllText($tmp, [Text.Encoding]::UTF8)) $blob "$Root\library\library.json"
        'Đã ký library\library.json. Giờ hãy commit và push thư mục library.'
    }
} finally {
    Pop-Location
    if (Test-Path $tmp) { Remove-Item $tmp }
}
