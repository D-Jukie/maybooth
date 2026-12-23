# Phát hành một phiên bản: đóng gói, tạo MSI, ký tệp phiên bản cho tính năng cập nhật trong app.
#   release.ps1 -NewKey             tạo khoá ký (chỉ làm một lần, trước bản đầu tiên)
#   release.ps1 -BackupKey D:\x.key chép khoá ra nơi an toàn; mất khoá là app cũ không nhận bản mới nữa
#   release.ps1 -RestoreKey D:\x.key lấy lại khoá trên máy khác
#   release.ps1                     tạo dist\release-<phiên bản>\: MayBooth-<phiên bản>.msi + update.json
#   release.ps1 -Msi <tệp> -Out <thư mục> [-Url <địa chỉ tệp msi>]   chỉ ký một MSI có sẵn (kiểm thử)
# Sau đó tạo bản phát hành trên GitHub với thẻ v<phiên bản> và tải CẢ HAI tệp lên.
param([switch]$NewKey, [string]$BackupKey, [string]$RestoreKey, [string]$Msi, [string]$Out, [string]$Url, [string]$KeyFile = "$env:USERPROFILE\.maybooth\release.key")
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$pub = Join-Path $root 'crates\pb-engine\src\update.pub'

. "$PSScriptRoot\key.ps1"

if ($NewKey) {
    if (Test-Path $KeyFile) { throw "Đã có khoá ở $KeyFile. Đổi khoá sẽ làm các bản app đã phát hành không nhận cập nhật nữa." }
    $p = New-Object Security.Cryptography.CngKeyCreationParameters
    $p.ExportPolicy = [Security.Cryptography.CngExportPolicies]::AllowPlaintextExport
    $k = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, [NullString]::Value, $p) # không đặt tên: Windows không giữ lại bản nào
    $blob = $k.Export([Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
    Save-Key $blob
    if ($KeyFile -eq "$env:USERPROFILE\.maybooth\release.key") { [IO.File]::WriteAllText($pub, (Get-Public $blob)) }
    "Đã tạo khoá: $KeyFile"; "Khoá công khai: $(Get-Public $blob)"
    return
}
if ($BackupKey) {
    if (Test-Path $BackupKey) { throw "$BackupKey đã tồn tại" }
    [IO.File]::WriteAllBytes($BackupKey, (Read-Key)); "Đã chép khoá ra $BackupKey. Ai có tệp này đều ký được bản cập nhật: giữ kín."
    return
}
if ($RestoreKey) {
    if (Test-Path $KeyFile) { throw "Đã có khoá ở $KeyFile" }
    $blob = [IO.File]::ReadAllBytes($RestoreKey)
    if ((Get-Public $blob) -ne (Get-Content $pub -Raw).Trim()) { throw 'Khoá này không khớp với update.pub của app' }
    Save-Key $blob; "Đã khôi phục khoá vào $KeyFile"
    return
}

$blob = Read-Key
if (-not $Msi) {
    if ((Get-Public $blob) -ne (Get-Content $pub -Raw).Trim()) { throw 'Khoá ký không khớp với update.pub: app sẽ từ chối bản này' }
    & "$PSScriptRoot\package.ps1" -Name MayBooth-moi
    & "$PSScriptRoot\msi.ps1" -From 'dist\MayBooth-moi'
    $v = (Get-Item "$root\dist\MayBooth-moi\MayBooth.exe").VersionInfo
    $Msi = "$root\dist\MayBooth-{0}.{1}.{2}.msi" -f $v.FileMajorPart, $v.FileMinorPart, $v.FileBuildPart
}
if ((Split-Path $Msi -Leaf) -notmatch '^MayBooth-(\d+\.\d+\.\d+)\.msi$') { throw "Tên tệp phải là MayBooth-<phiên bản>.msi: $Msi" }
$version = $Matches[1]
$notes = (Get-Content "$root\installer\release-notes.json" -Raw -Encoding UTF8 | ConvertFrom-Json).$version
if (-not $notes) { throw "installer\release-notes.json chưa có điểm mới của bản $version" }
if (-not $Out) { $Out = "$root\dist\release-$version" }
if (-not $Url) { $Url = "https://github.com/D-Jukie/maybooth/releases/download/v$version/MayBooth-$version.msi" }
New-Item -ItemType Directory -Force $Out | Out-Null
if ((Split-Path $Msi) -ne $Out) { Copy-Item $Msi $Out -Force }
$data = [ordered]@{
    version = $version
    date    = Get-Date -Format 'dd.MM.yyyy'
    notes   = [ordered]@{ vi = @($notes.vi); en = @($notes.en) }
    files   = [ordered]@{ x86_64 = [ordered]@{ url = $Url; size = (Get-Item $Msi).Length; sha256 = (Get-FileHash $Msi -Algorithm SHA256).Hash.ToLower() } }
} | ConvertTo-Json -Depth 6 -Compress
Write-Signed $data $blob "$Out\update.json"
"Xong bản ${version}: $Out"
"Tạo bản phát hành trên GitHub với thẻ v$version rồi tải lên: MayBooth-$version.msi và update.json"
