# Downloads scrcpy 4.1 (with adb) into bin/ and checks that it is the official file.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$url = 'https://github.com/Genymobile/scrcpy/releases/download/v4.1/scrcpy-win64-v4.1.zip'
$expected = '5b12172b3264b2889f4583ee64752ce832e29bc8b1089dca81093459697165db'

$bin = Join-Path (Split-Path $PSScriptRoot -Parent) 'bin'
$work = Join-Path ([IO.Path]::GetTempPath()) ("miroglide-tools-" + [Guid]::NewGuid())
New-Item -ItemType Directory $work | Out-Null
try {
    $zip = Join-Path $work 'scrcpy.zip'
    Write-Host 'Downloading scrcpy 4.1...'
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest $url -OutFile $zip -UseBasicParsing
    $actual = (Get-FileHash $zip -Algorithm SHA256).Hash
    if ($actual -ne $expected) { throw "This isn't the expected file (SHA-256 $actual). Nothing was installed." }
    Expand-Archive $zip $work
    New-Item -ItemType Directory -Force $bin | Out-Null
    Copy-Item (Join-Path $work 'scrcpy-win64-v4.1\*') $bin -Recurse -Force
    Write-Host "Done. The tools are in $bin"
} finally {
    Remove-Item $work -Recurse -Force
}
