# Tạo bộ cài dist\MayBooth-<phiên bản>.msi từ một bản đã đóng gói (package.ps1).
#   msi.ps1                              lấy dist\MayBooth-moi
#   msi.ps1 -From releases\v1.2.0\MayBooth
param([string]$From = 'dist\MayBooth-moi')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Push-Location $root
try {
    $src = (Resolve-Path $From).Path
    $v = (Get-Item "$src\MayBooth.exe").VersionInfo
    $version = '{0}.{1}.{2}' -f $v.FileMajorPart, $v.FileMinorPart, $v.FileBuildPart
    $work = Join-Path $root 'target\msi'
    New-Item -ItemType Directory -Force $work | Out-Null

    # WiX chỉ để trong target, không cài vào máy. Kiểm mã SHA256 trước khi dùng.
    $wix = Join-Path $root 'target\wix314'
    if (-not (Test-Path "$wix\light.exe")) {
        $zip = "$work\wix314.zip"
        [Net.ServicePointManager]::SecurityProtocol = 'Tls12'
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip' -OutFile $zip -UseBasicParsing
        if ((Get-FileHash $zip).Hash -ne '6AC824E1642D6F7277D0ED7EA09411A508F6116BA6FAE0AA5F2C7DAA2FF43D31') { throw 'Tệp WiX tải về không đúng mã SHA256' }
        Expand-Archive $zip $wix -Force
    }

    # Mỗi thư mục một component. Mã GUID tính từ đường dẫn nên giữ nguyên giữa các lần dựng.
    $md5 = [Security.Cryptography.MD5]::Create()
    function Get-Hex([string]$s) { ([BitConverter]::ToString($md5.ComputeHash([Text.Encoding]::UTF8.GetBytes("MayBooth|$($s.ToLower())"))) -replace '-', '') }
    function Get-Xml([string]$s) { [Security.SecurityElement]::Escape($s) }
    $script:dirs = New-Object Text.StringBuilder
    $script:refs = New-Object Text.StringBuilder
    $script:count = 0
    function Add-Folder([string]$path, [string]$rel, [string]$id) {
        $h = Get-Hex "dir:$rel"
        [void]$script:dirs.AppendLine("<Component Id=`"c$h`" Guid=`"$(([guid]$h).ToString().ToUpper())`" Win64=`"yes`">")
        [void]$script:dirs.AppendLine("<RegistryValue Root=`"HKCU`" Key=`"Software\MayBooth\Setup`" Name=`"$h`" Type=`"integer`" Value=`"1`" KeyPath=`"yes`" /><RemoveFolder Id=`"r$h`" On=`"uninstall`" />")
        $files = @(Get-ChildItem -LiteralPath $path -File | ForEach-Object { @{ Name = $_.Name; Full = $_.FullName } })
        # Thư viện Visual C++ mà onnxruntime.dll cần: đặt cạnh exe để máy mới cài Windows cũng chạy được.
        if ($rel -eq '') {
            foreach ($d in Get-ChildItem "$root\installer\vc\*.dll") { if ($files.Name -notcontains $d.Name) { $files += @{ Name = $d.Name; Full = $d.FullName } } }
        }
        foreach ($f in $files) {
            $script:count++
            $fid = if ("$rel\$($f.Name)" -eq '\MayBooth.exe') { 'MainExe' } else { 'f' + (Get-Hex "file:$rel\$($f.Name)") }
            [void]$script:dirs.AppendLine("<File Id=`"$fid`" Name=`"$(Get-Xml $f.Name)`" Source=`"$(Get-Xml $f.Full)`" />")
        }
        [void]$script:dirs.AppendLine('</Component>')
        [void]$script:refs.AppendLine("<ComponentRef Id=`"c$h`" />")
        foreach ($d in Get-ChildItem -LiteralPath $path -Directory) {
            $r = "$rel\$($d.Name)"
            $i = "d$(Get-Hex "dir:$r")"
            [void]$script:dirs.AppendLine("<Directory Id=`"$i`" Name=`"$(Get-Xml $d.Name)`">")
            Add-Folder $d.FullName $r $i
            [void]$script:dirs.AppendLine('</Directory>')
        }
    }
    Add-Folder $src '' 'INSTALLDIR'
    $xml = "<?xml version=`"1.0`" encoding=`"utf-8`"?>`n<Wix xmlns=`"http://schemas.microsoft.com/wix/2006/wi`"><Fragment><DirectoryRef Id=`"INSTALLDIR`">`n$($script:dirs)</DirectoryRef></Fragment><Fragment><ComponentGroup Id=`"FileList`">`n$($script:refs)</ComponentGroup></Fragment></Wix>"
    [IO.File]::WriteAllText("$work\files.wxs", $xml, (New-Object Text.UTF8Encoding $false))

    & "$wix\candle.exe" -nologo -arch x64 "-dVersion=$version" -out "$work\" installer\MayBooth.wxs "$work\files.wxs"
    if ($LASTEXITCODE -ne 0) { throw 'candle lỗi' }
    $out = Join-Path $root "dist\MayBooth-$version.msi"
    # ICE61: cố ý cho cài đè cùng số phiên bản. ICE91: cố ý chỉ cài cho một người dùng. ICE60: tệp phông chữ, vô hại.
    & "$wix\light.exe" -nologo -sice:ICE61 -sice:ICE91 -sice:ICE60 -spdb -ext WixUIExtension -ext WixUtilExtension '-cultures:vi-VN;en-US' -loc installer\vi-vn.wxl -b $root -out $out "$work\MayBooth.wixobj" "$work\files.wixobj"
    if ($LASTEXITCODE -ne 0) { throw 'light lỗi' }
    'Xong: {0} ({1} tệp, {2:N0} MB)' -f $out, $script:count, ((Get-Item $out).Length / 1MB)
} finally { Pop-Location }
