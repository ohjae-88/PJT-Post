# 배포 빌드: dist\post-tracker.exe 하나를 만든다.
#   powershell -ExecutionPolicy Bypass -File scripts\build.ps1
# 빌드 폴더는 C:\cargo-target-post (PJT Block의 C:\cargo-target과 섞지 않는다).
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$env:CARGO_TARGET_DIR = 'C:\cargo-target-post'

Push-Location (Join-Path $root 'ui')
try {
    if (-not (Test-Path node_modules)) { npm install --no-audit --no-fund; if ($LASTEXITCODE) { throw 'npm install 실패' } }
    npm run build; if ($LASTEXITCODE) { throw '화면 빌드 실패' }
} finally { Pop-Location }

Push-Location (Join-Path $root 'app')
try {
    cargo test --release; if ($LASTEXITCODE) { throw '시험 실패' }
    cargo build --release --features custom-protocol; if ($LASTEXITCODE) { throw '프로그램 빌드 실패' }
} finally { Pop-Location }

$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item 'C:\cargo-target-post\release\post-tracker.exe' (Join-Path $dist 'post-tracker.exe') -Force
$mb = [math]::Round((Get-Item (Join-Path $dist 'post-tracker.exe')).Length / 1MB, 1)
Write-Host "완료: dist\post-tracker.exe ($mb MB)"
