# Windows 빌드 VM 안에서 도는 빌드. tools/local-release.sh 가 소스와 resources 를 보내고 이 파일을 실행한다.
param([string]$Src = "C:\build\src")
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
function Step($name, [scriptblock]$run) {
  Write-Host "==== $name"
  & $run
  if ($LASTEXITCODE) { throw "$name 실패 (코드 $LASTEXITCODE)" }
}
Set-Location $Src
$env:CARGO_TARGET_DIR = "C:\build\target"
$env:MODUPDF_RELEASE_REPO = (Get-Content C:\build\release_repo -Raw).Trim()
$env:MODUPDF_PDFIUM = "$Src\resources\pdfium"
$env:MODUPDF_QPDF = "$Src\resources\qpdf\bin\qpdf.exe"
# 판: standard(pypdf 포함) / lite(미포함). local-release.sh 가 C:\build\edition 에 적어 보낸다.
$Edition = if (Test-Path C:\build\edition) { (Get-Content C:\build\edition -Raw).Trim() } else { "standard" }
if ($Edition -eq "lite") {
  $env:MODUPDF_EDITION = "lite"
  # 설치 파일에 python 폴더를 넣지 않는다(설치 훅이 이전 python 폴더를 지운다)
  $conf = Get-Content "$Src\src-tauri\tauri.windows.conf.json" -Raw | ConvertFrom-Json
  $conf.bundle.resources.PSObject.Properties.Remove("../resources/python/")
  [IO.File]::WriteAllText("$Src\src-tauri\tauri.windows.conf.json", ($conf | ConvertTo-Json -Depth 10), (New-Object Text.UTF8Encoding $false))
} else { Remove-Item Env:MODUPDF_EDITION -ErrorAction SilentlyContinue }
Write-Host "==== 판: $Edition"
Step "엔진 시험(Windows)" { cargo test --release -p modupdf-engine }
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content C:\build\updater.key -Raw).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
Remove-Item C:\build\target\release\bundle -Recurse -Force -ErrorAction SilentlyContinue
Push-Location src-tauri
Step "설치 파일 빌드" { cargo tauri build }
Pop-Location
Remove-Item C:\build\updater.key -ErrorAction SilentlyContinue   # 서명이 끝났으면 비밀키 파일은 지운다
Write-Host "BUILD-OK"
