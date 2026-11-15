Write-Host "==========================================" -ForegroundColor Cyan
Write-Host "      Building UPHOLD Release Binaries    " -ForegroundColor Cyan
Write-Host "==========================================" -ForegroundColor Cyan

$cargoPath = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargoPath) {
    Write-Error "Cargo was not found in PATH."
    exit 1
}

Write-Host "Compiling release binaries..." -ForegroundColor Yellow
cargo build --release --manifest-path "$PSScriptRoot\..\Cargo.toml" --bins

if ($LASTEXITCODE -eq 0) {
    Write-Host "Build Succeeded!" -ForegroundColor Green
    Write-Host "Binaries located at: uphold/target/release/" -ForegroundColor Green
    Write-Host " - uphold.exe" -ForegroundColor White
    Write-Host " - uphold-setup.exe" -ForegroundColor White
} else {
    Write-Error "Build failed with exit code $LASTEXITCODE"
}
