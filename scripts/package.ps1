# Builds the Windows release, zips it into dist\ and attaches the zip to a draft GitHub release
# v<version>, creating the draft if needed. Publish the draft by hand on GitHub. Run it from
# anywhere:
#
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1 -NoUpload   # only make the zip
#
# Uploading needs the GitHub CLI (gh), signed in, and a commit that is pushed and has no
# uncommitted changes. Linux and macOS packages are made on those systems with scripts/package.sh.

param([switch]$NoUpload)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'

# Stops the script if the last program failed.
function Assert-Ran($what) {
    if ($LASTEXITCODE -ne 0) { throw "$what failed ($LASTEXITCODE)" }
}

# The release for this tag, or nothing. Drafts are included.
function Get-Release($tag) {
    $json = gh release list --limit 1000 --json 'tagName,isDraft' | Out-String
    Assert-Ran 'gh release list'
    $all = $json | ConvertFrom-Json
    $all | Where-Object { $_.tagName -eq $tag }
}

# Stops unless a package built now can go on the release: it must come from exactly the commit the
# release is for. Returns that commit.
function Assert-CanUpload($tag) {
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
        throw 'the GitHub CLI (gh) is not installed; use -NoUpload to only make the zip'
    }
    $changes = git status --porcelain
    Assert-Ran 'git status'
    if ($changes) { throw 'there are uncommitted changes; commit them or use -NoUpload' }
    $head = git rev-parse HEAD
    Assert-Ran 'git rev-parse'
    git fetch --quiet origin
    Assert-Ran 'git fetch'
    if (-not (git branch --remotes --contains $head)) {
        throw 'this commit is not on GitHub; push it or use -NoUpload'
    }

    # An annotated tag lists its commit on a second line ending in ^{}, so take the last line.
    $remoteTag = @(git ls-remote origin "refs/tags/$tag" "refs/tags/$tag^{}")
    Assert-Ran 'git ls-remote'
    $tagged = if ($remoteTag) { ($remoteTag[-1] -split '\s+')[0] }
    if (-not $tagged -and (git tag --list $tag)) {
        $tagged = git rev-parse "refs/tags/$tag^{commit}"
    }
    if ($tagged -and $tagged -ne $head) {
        throw "tag $tag is on another commit; check it out, or raise the version with cargo bump"
    }

    $release = Get-Release $tag
    if ($release -and -not $release.isDraft) {
        throw "release $tag is already published; raise the version with cargo bump"
    }
    if ($release -and -not $tagged) {
        $draft = gh release view $tag --json targetCommitish | Out-String
        Assert-Ran 'gh release view'
        if (($draft | ConvertFrom-Json).targetCommitish -ne $head) {
            throw "the draft $tag is for another commit; check that one out, or delete the draft"
        }
    }
    $head
}

Push-Location $root
$oldFlags = $env:RUSTFLAGS
try {
    $found = Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1
    if (-not $found) { throw 'no version in Cargo.toml' }
    $version = $found.Matches[0].Groups[1].Value
    $tag = "v$version"
    $package = "microtoys-$tag-windows-x64"

    # Checked before the build, so a problem shows up right away.
    if (-not $NoUpload) { $commit = Assert-CanUpload $tag }

    # Links the C runtime in, so players need no Visual C++ redistributable.
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build --release --locked -p microtoys --target $target
    Assert-Ran 'cargo build'

    $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $stage = Join-Path 'dist' $package
    $zip = "$stage.zip"
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    New-Item -ItemType Directory -Force $stage | Out-Null
    Copy-Item (Join-Path $targetDir "$target\release\microtoys.exe"), README.md, CHANGELOG.md $stage
    Compress-Archive -Path $stage -DestinationPath $zip -Force
    Remove-Item -Recurse -Force $stage
    Write-Host "Made $(Join-Path $root $zip)"

    if (-not $NoUpload) {
        if (-not (Get-Release $tag)) {
            gh release create $tag --draft --target $commit --title "MicroToys $tag" `
                --notes 'Changes are listed in CHANGELOG.md, included in each download.'
            Assert-Ran 'gh release create'
        }
        # --clobber replaces a package uploaded by an earlier run.
        gh release upload $tag $zip --clobber
        Assert-Ran 'gh release upload'
        Write-Host "Attached to the draft release $tag. Publish it on GitHub when it is ready."
    }
}
finally {
    $env:RUSTFLAGS = $oldFlags
    Pop-Location
}
