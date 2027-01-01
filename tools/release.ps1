# Publishes the version in Cargo.toml: tests, builds and signs smooth.exe on this computer and uploads it as a GitHub release,
# which every running copy then offers as an update. GitHub never sees the key, so whoever gets into the account there
# still cannot send anybody a program.
#
# Before: write `## x.y.z` in CHANGELOG.md, set the version in Cargo.toml, commit and push.
# Usage: powershell -ExecutionPolicy Bypass -File tools\release.ps1 [-Check]
param(
    # Do everything up to the signature, and publish nothing.
    [switch]$Check
)

$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$repo = Split-Path -Parent $PSScriptRoot
$gh = 'Azaki12/smooth'
function Assert-Done([string]$what) { if ($LASTEXITCODE -ne 0) { throw "$what failed." } }

Push-Location $repo
try {
    if ((Get-Content Cargo.toml -Raw) -notmatch '(?m)^version = "(\d+\.\d+\.\d+)"') { throw 'No version in Cargo.toml.' }
    $version = $Matches[1]
    $tag = "v$version"
    $log = [IO.File]::ReadAllText((Join-Path $repo 'CHANGELOG.md')) -replace "`r", ''
    if ($log -notmatch "(?ms)^## $([regex]::Escape($version))\s*\n(.*?)(?=^## |\z)") { throw "No section $version in CHANGELOG.md." }
    $notes = $Matches[1].Trim()
    if (-not $notes) { throw "Nothing is written about $version in CHANGELOG.md." }

    if (-not $Check) {
        # The release is tagged on this commit, so GitHub must already have it.
        if (git status --porcelain) { throw 'Commit your changes first.' }
        git fetch --quiet origin
        Assert-Done 'Asking GitHub'
        git merge-base --is-ancestor HEAD origin/main
        if ($LASTEXITCODE -ne 0) { throw 'This commit is not on origin/main yet. Push first.' }
        $commit = (git rev-parse HEAD).Trim()

        # The GitHub sign-in from Git Credential Manager; never written anywhere.
        $env:GIT_TERMINAL_PROMPT = '0'
        [Console]::InputEncoding = New-Object System.Text.UTF8Encoding $false
        $psi = New-Object System.Diagnostics.ProcessStartInfo 'git', 'credential fill'
        $psi.UseShellExecute = $false
        $psi.RedirectStandardInput = $true
        $psi.RedirectStandardOutput = $true
        $git = [System.Diagnostics.Process]::Start($psi)
        $git.StandardInput.Write("protocol=https`nhost=github.com`n`n")
        $git.StandardInput.Close()
        $cred = $git.StandardOutput.ReadToEnd() -split "`n"
        $git.WaitForExit()
        $token = ($cred | Where-Object { $_ -like 'password=*' }) -replace '^password=', ''
        if (-not $token) { throw 'No GitHub sign-in found. Run "git push" once to sign in.' }
        $headers = @{
            Authorization          = "Bearer $token"
            Accept                 = 'application/vnd.github+json'
            'X-GitHub-Api-Version' = '2022-11-28'
        }
        try {
            Invoke-RestMethod -Headers $headers "https://api.github.com/repos/$gh/releases/tags/$tag" | Out-Null
            throw "$tag is already released. Raise the version in Cargo.toml."
        } catch [System.Net.WebException] {
            if ($_.Exception.Response.StatusCode -ne 'NotFound') { throw }
        }
    }

    cargo test --workspace --locked -j 4
    Assert-Done 'A test'
    # Error messages name the source files of libraries, and those are in the folder of whoever builds it.
    # They take the place of those in .cargo\config.toml, so the one from there is here as well.
    $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$env:USERPROFILE=~", '-Ctarget-feature=+crt-static') -join [char]0x1f
    try {
        cargo build --release --locked -j 4 -p smooth-shell
        Assert-Done 'The build'
    } finally { Remove-Item Env:CARGO_ENCODED_RUSTFLAGS }
    $exe = Join-Path $repo 'target\release\smooth.exe'
    if ([Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe)).Contains($env:USERPROFILE)) { throw 'The program contains the address of your user folder.' }
    if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe)) -match 'VCRUNTIME\d+\.dll') { throw 'The program needs the C runtime, which a new Windows does not have.' }
    $says = (& $exe --version | Out-String).Trim()
    if ($says -ne "Smooth $version") { throw "The program says it is '$says'." }

    $signature = & cargo run -q -j 4 -p smooth-platform --example release_key -- sign $exe $version | Select-Object -Last 1
    if ($LASTEXITCODE -ne 0 -or $signature -notmatch '^[0-9a-f]{128}$') { throw 'Signing failed.' }
    if ($Check) {
        Write-Host "$tag is ready to be released. Nothing was published."
        return
    }

    # GitHub does not show comments; Smooth reads the signature from it. A draft until the file is up, so no copy sees half a release.
    $body = @{
        tag_name         = $tag
        target_commitish = $commit
        name             = "Smooth $version"
        body             = "$notes`n`n<!-- signature $signature -->`n"
        draft            = $true
    } | ConvertTo-Json
    $release = Invoke-RestMethod -Method Post -Headers $headers -ContentType 'application/json; charset=utf-8' `
        -Body ([Text.Encoding]::UTF8.GetBytes($body)) "https://api.github.com/repos/$gh/releases"
    Write-Host 'Uploading smooth.exe ...'
    $asset = Invoke-RestMethod -Method Post -Headers $headers -ContentType 'application/octet-stream' `
        -InFile $exe "https://uploads.github.com/repos/$gh/releases/$($release.id)/assets?name=smooth.exe"
    $sum = 'sha256:' + (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
    if ($asset.digest -ne $sum) { throw "GitHub has another file than this one. The draft of $tag was not published." }
    $done = Invoke-RestMethod -Method Patch -Headers $headers -ContentType 'application/json' `
        -Body '{"draft":false,"make_latest":"true"}' "https://api.github.com/repos/$gh/releases/$($release.id)"
    Write-Host "Released ${tag}: $($done.html_url)"
} finally { Pop-Location }
