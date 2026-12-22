# Signs one file with Microsoft Artifact Signing. Tauri calls this for the app
# binary, the uninstaller and each installer (see .github/workflows/release.yml).
#
# Authentication comes from an existing `az login`; no secret is read here.
param([Parameter(Mandatory = $true)][string]$File)

$ErrorActionPreference = "Stop"

foreach ($name in "ARTIFACT_SIGNING_DLIB", "ARTIFACT_SIGNING_METADATA", "SIGNTOOL_PATH") {
    $value = [Environment]::GetEnvironmentVariable($name)
    if (-not $value) { throw "$name is not set" }
    if (-not (Test-Path -LiteralPath $value)) { throw "$name points to a missing file: $value" }
}

& $env:SIGNTOOL_PATH sign /v /fd SHA256 `
    /tr "http://timestamp.acs.microsoft.com" /td SHA256 `
    /d "WHY Node" `
    /dlib $env:ARTIFACT_SIGNING_DLIB /dmdf $env:ARTIFACT_SIGNING_METADATA `
    $File
if ($LASTEXITCODE -ne 0) { throw "signtool failed for $File (exit code $LASTEXITCODE)" }
