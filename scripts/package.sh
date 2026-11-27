#!/usr/bin/env bash
# Builds the release for the system it runs on, packages it into dist/ and attaches the package to
# a draft GitHub release v<version>, creating the draft if needed. Publish the draft by hand on
# GitHub. Run it from anywhere:
#
#   bash scripts/package.sh
#   bash scripts/package.sh --no-upload   # only make the package
#
# Uploading needs the GitHub CLI (gh), signed in, and a commit that is pushed and has no
# uncommitted changes.
#
# Makes a .tar.gz on 64-bit Linux, or a zipped .app on an Apple Silicon Mac. The Windows package
# is made with scripts/package.ps1. Both packages here are labelled experimental until they have
# been played on real machines.
#
# Linux needs these first (Debian/Ubuntu names):
#   sudo apt-get install build-essential pkg-config libasound2-dev libudev-dev \
#       libwayland-dev libxkbcommon-dev
# The Linux game needs a glibc at least as new as the one it was built with, so build on the oldest
# system you want to support.
set -euo pipefail

die() {
    echo "$*" >&2
    exit 1
}

upload=yes
case "${1-}" in
    "") ;;
    --no-upload) upload=no ;;
    *) die "usage: bash scripts/package.sh [--no-upload]" ;;
esac

cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)
[ -n "$version" ] || die "no version in Cargo.toml"
tag="v$version"

# Prints "true" for a draft release of this tag, "false" for a published one, nothing for none.
release_is_draft() {
    gh release list --limit 1000 --json tagName,isDraft \
        --jq ".[] | select(.tagName == \"$tag\") | .isDraft"
}

# Stops unless a package built now can go on the release: it must come from exactly the commit the
# release is for. Sets `commit` to that commit.
check_can_upload() {
    command -v gh > /dev/null || die "the GitHub CLI (gh) is not installed; use --no-upload"
    changes=$(git status --porcelain)
    [ -z "$changes" ] || die "there are uncommitted changes; commit them or use --no-upload"
    commit=$(git rev-parse HEAD)
    git fetch --quiet origin
    on_remote=$(git branch --remotes --contains "$commit")
    [ -n "$on_remote" ] || die "this commit is not on GitHub; push it or use --no-upload"

    # An annotated tag lists its commit on a second line ending in ^{}, so take the last line.
    remote_tag=$(git ls-remote origin "refs/tags/$tag" "refs/tags/$tag^{}")
    tagged=$(printf '%s\n' "$remote_tag" | tail -n 1 | cut -f 1)
    if [ -z "$tagged" ] && [ -n "$(git tag --list "$tag")" ]; then
        tagged=$(git rev-parse "refs/tags/$tag^{commit}")
    fi
    if [ -n "$tagged" ] && [ "$tagged" != "$commit" ]; then
        die "tag $tag is on another commit; check it out, or raise the version with cargo bump"
    fi

    draft=$(release_is_draft)
    [ "$draft" != false ] || die "release $tag is already published; raise the version with cargo bump"
    if [ "$draft" = true ] && [ -z "$tagged" ]; then
        draft_commit=$(gh release view "$tag" --json targetCommitish --jq .targetCommitish)
        [ "$draft_commit" = "$commit" ] ||
            die "the draft $tag is for another commit; check that one out, or delete the draft"
    fi
}

case "$(uname -s)-$(uname -m)" in
    Linux-x86_64)
        target=x86_64-unknown-linux-gnu
        name=linux-x64-experimental
        ;;
    Darwin-arm64)
        target=aarch64-apple-darwin
        name=macos-arm64-experimental
        ;;
    *)
        echo "no package for $(uname -s) on $(uname -m)" >&2
        exit 1
        ;;
esac
package="microtoys-$tag-$name"

# Checked before the build, so a problem shows up right away.
if [ "$upload" = yes ]; then
    check_can_upload
fi

cargo build --release --locked -p microtoys --target "$target"
binary="${CARGO_TARGET_DIR:-target}/$target/release/microtoys"

stage="dist/$package"
rm -rf "$stage"
mkdir -p "$stage"
cp README.md CHANGELOG.md "$stage/"

if [ "$(uname -s)" = Linux ]; then
    cp "$binary" "$stage/"
    "$stage/microtoys" --version
    out="$stage.tar.gz"
    tar -czf "$out" -C dist "$package"
else
    app="$stage/MicroToys.app/Contents"
    mkdir -p "$app/MacOS" "$app/Resources"
    cp "$binary" "$app/MacOS/"

    iconset="$stage.iconset"
    mkdir -p "$iconset"
    for size in 16 32 128 256; do
        sips -z $size $size icon/icon.png --out "$iconset/icon_${size}x${size}.png" > /dev/null
    done
    iconutil -c icns "$iconset" -o "$app/Resources/icon.icns"
    rm -rf "$iconset"

    cat > "$app/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>MicroToys</string>
    <key>CFBundleIdentifier</key><string>io.github.karlstulik.microtoys</string>
    <key>CFBundleExecutable</key><string>microtoys</string>
    <key>CFBundleIconFile</key><string>icon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
    plutil -lint "$app/Info.plist"
    # An ad-hoc signature: enough to run, but not notarised, so Gatekeeper still warns.
    codesign --force --sign - "$stage/MicroToys.app"
    "$app/MacOS/microtoys" --version
    out="$stage.zip"
    ditto -c -k --keepParent "$stage" "$out"
fi

rm -rf "$stage"
echo "Made $PWD/$out"

if [ "$upload" = yes ]; then
    draft=$(release_is_draft)
    if [ -z "$draft" ]; then
        gh release create "$tag" --draft --target "$commit" --title "MicroToys $tag" \
            --notes "Changes are listed in CHANGELOG.md, included in each download."
    fi
    # --clobber replaces a package uploaded by an earlier run.
    gh release upload "$tag" "$out" --clobber
    echo "Attached to the draft release $tag. Publish it on GitHub when it is ready."
fi
