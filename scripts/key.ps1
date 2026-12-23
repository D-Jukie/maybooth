# Khoá ký dùng chung cho release.ps1 và library.ps1 (nạp bằng dấu chấm). Cần có $KeyFile và $root.
Add-Type -AssemblyName System.Security

# Khoá riêng nằm ngoài dự án, được Windows mã hoá theo tài khoản đang đăng nhập (DPAPI).
function Save-Key([byte[]]$blob) {
    New-Item -ItemType Directory -Force (Split-Path $KeyFile) | Out-Null
    [IO.File]::WriteAllBytes($KeyFile, [Security.Cryptography.ProtectedData]::Protect($blob, $null, 'CurrentUser'))
}
function Read-Key {
    if (-not (Test-Path $KeyFile)) { throw "Chưa có khoá ký ở $KeyFile. Chạy release.ps1 -NewKey (lần đầu) hoặc -RestoreKey." }
    , [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($KeyFile), $null, 'CurrentUser')
}
function Get-Signer([byte[]]$blob) {
    $k = [Security.Cryptography.CngKey]::Import($blob, [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
    New-Object Security.Cryptography.ECDsaCng $k
}
function Get-Hex([byte[]]$b) { ([BitConverter]::ToString($b) -replace '-', '').ToLower() }
# Khối khoá: 4 byte loại, 4 byte độ dài, rồi X và Y (mỗi phần 32 byte).
function Get-Public([byte[]]$blob) { Get-Hex $blob[8..71] }

# Ghi {"data": ..., "sig": ...}: đúng dạng mà app đọc trong update.rs và effects.rs.
function Write-Signed([string]$data, [byte[]]$blob, [string]$file) {
    $hash = [Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($data))
    $signer = Get-Signer $blob
    $sig = $signer.SignHash($hash)
    if (-not $signer.VerifyHash($hash, $sig)) { throw 'Chữ ký vừa tạo không hợp lệ' }
    [IO.File]::WriteAllText($file, ([ordered]@{ data = $data; sig = (Get-Hex $sig) } | ConvertTo-Json -Compress), (New-Object Text.UTF8Encoding $false))
}
