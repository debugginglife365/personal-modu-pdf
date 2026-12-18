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
Step "엔진 시험(Windows)" { cargo test --release -p modupdf-engine }
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content C:\build\updater.key -Raw).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
Remove-Item C:\build\target\release\bundle -Recurse -Force -ErrorAction SilentlyContinue
Push-Location src-tauri
Step "설치 파일 빌드" { cargo tauri build }
Pop-Location
Remove-Item C:\build\updater.key -ErrorAction SilentlyContinue   # 서명이 끝났으면 비밀키 파일은 지운다
Write-Host "BUILD-OK"
