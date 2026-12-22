# Tạo THIRD-PARTY.txt: bản quyền và giấy phép của mọi thành phần bên thứ ba có trong bản phát hành.
# Chạy lại khi thêm, bớt hoặc nâng cấp thư viện hay model.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$target = 'x86_64-pc-windows-gnullvm'
$registry = Join-Path $(if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }) 'registry\src'
$sources = @(Get-ChildItem $registry -Directory)
Push-Location $root
try {
    $tree = cargo tree --locked -p photobooth -e normal --prefix none -f '{p}|{l}' --target $target
    if ($LASTEXITCODE -ne 0) { throw 'cargo tree lỗi' }
} finally { Pop-Location }
$list = New-Object Collections.Generic.List[string]
$texts = [ordered]@{} # nội dung rút gọn -> @{ Text; Users }
foreach ($line in $tree | ForEach-Object { $_ -replace ' \(\*\)$', '' } | Sort-Object -Unique) {
    if ($line -notmatch '^(\S+) v([^ |]+)[^|]*\|(.*)$') { continue }
    $name, $version, $license = $Matches[1], $Matches[2], $Matches[3]
    if ($name -in 'photobooth', 'pb-engine') { continue }
    $list.Add("$name $version - $license")
    $dir = $sources | ForEach-Object { Join-Path $_.FullName "$name-$version" } | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $dir) { throw "Không thấy mã nguồn của $name $version" }
    $files = Get-ChildItem $dir | Where-Object { $_.Name -match '^(LICEN|COPYING|COPYRIGHT|NOTICE|UNLICENSE)' } | ForEach-Object { if ($_.PSIsContainer) { Get-ChildItem $_.FullName -File } else { $_ } }
    foreach ($f in $files) {
        $t = [IO.File]::ReadAllText($f.FullName).Trim() -replace "`r`n", "`n"
        $key = $t -replace '\s+', ' '
        if (-not $key) { continue }
        if (-not $texts.Contains($key)) { $texts[$key] = @{ Text = $t; Users = New-Object Collections.Generic.List[string] } }
        if (-not $texts[$key].Users.Contains($name)) { $texts[$key].Users.Add($name) }
    }
}
$bar = '=' * 78
$o = New-Object Text.StringBuilder
function Add-Text([string]$s) { [void]$o.Append($s + "`n") }
Add-Text @"
Mây Booth - third-party notices / Thông báo về thành phần bên thứ ba

Mây Booth is made with Slint (https://slint.dev), used under the Slint Royalty-free license 2.0.

MODELS AND RUNTIME
  YuNet (face_yunet.onnx) - MIT - https://github.com/opencv/opencv_zoo
  MediaPipe Face Landmarks, Selfie Multiclass (face_landmarks.onnx, selfie_multiclass.onnx) - Apache-2.0 - https://github.com/google-ai-edge/mediapipe
  MediaPipe Hands (hand_palm.onnx, hand_landmarks.onnx) - Apache-2.0 - https://github.com/opencv/opencv_zoo
  Longpipe (matting_medium.onnx, matting_large.onnx) - MIT - https://huggingface.co/Longpipe/longpipe
  GenderNet GoogLeNet (makeup_style.onnx) - Apache-2.0 - https://huggingface.co/onnxmodelzoo/gender_googlenet
  ONNX Runtime - MIT - runtime/onnxruntime-LICENSE.txt, runtime/onnxruntime-ThirdPartyNotices.txt
  Microsoft Visual C++ Runtime - Microsoft redistributable files
  Be Vietnam Pro, Yeseva One, Pacifico (fonts) - SIL OFL 1.1 - assets/fonts/OFL-*.txt
  The .onnx files may differ from the original models (format conversion).

RUST LIBRARIES
"@
foreach ($l in $list) { Add-Text "  $l" }
foreach ($f in Get-ChildItem "$root\installer\licenses\*.txt") { Add-Text "`n$bar`n$($f.BaseName)`n$bar`n$([IO.File]::ReadAllText($f.FullName).Trim() -replace "`r`n", "`n")" }
foreach ($t in $texts.Values) { Add-Text "`n$bar`n$($t.Users -join ', ')`n$bar`n$($t.Text)" }
$out = Join-Path $root 'THIRD-PARTY.txt'
[IO.File]::WriteAllText($out, $o.ToString(), (New-Object Text.UTF8Encoding $true))
'Xong: {0} ({1} thư viện, {2} giấy phép, {3:N0} KB)' -f $out, $list.Count, $texts.Count, ((Get-Item $out).Length / 1KB)
