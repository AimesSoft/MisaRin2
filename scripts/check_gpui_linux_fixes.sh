#!/usr/bin/env bash
# Guard the Linux GPUI dependency against regressing the compositor-owned CSD
# frame fix or the stylus-proximity hidden-cursor fix.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

fail() {
    printf 'gpui dependency guard failed: %s\n' "$*" >&2
    exit 1
}

bern_line="$(grep -m1 '^bern = ' Cargo.toml || true)"
rev="$(printf '%s\n' "$bern_line" | sed -n 's/.*rev = "\([^"]*\)".*/\1/p')"
url="$(printf '%s\n' "$bern_line" | sed -n 's/.*git = "\([^"]*\)".*/\1/p')"

[[ "$rev" =~ ^[0-9a-f]{40}$ ]] || fail "Cargo.toml has no valid Bern revision"
[[ "$url" == https://github.com/* ]] || fail "unexpected Bern repository URL: $url"

# Every direct Bern git dependency must resolve to the same guarded revision;
# a stale duplicate in Cargo.lock would silently build an older GPUI crate.
while IFS= read -r found; do
    [[ -n "$found" ]] || continue
    [[ "$found" == "$rev" ]] || fail "Cargo.toml or crates/*/Cargo.toml pins stale Bern revision $found (expected $rev)"
done < <(sed -n 's/.*github\.com\/[^/]*\/Bern\.git", *rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml crates/*/Cargo.toml | sort -u)

while IFS= read -r found; do
    [[ -n "$found" ]] || continue
    [[ "$found" == "$rev" ]] || fail "Cargo.lock contains stale Bern revision $found (expected $rev); run cargo update"
done < <(sed -n 's/.*github\.com\/[^/]*\/Bern\.git?rev=\([0-9a-f]*\)#.*/\1/p' Cargo.lock | sort -u)

grep -q "Bern.git?rev=${rev}#" Cargo.lock || fail "Cargo.lock does not contain the pinned Bern revision $rev"

source_dir="${BERN_SOURCE_DIR:-}"
source_is_git=""
if [[ -n "$source_dir" ]]; then
    if [[ -e "$source_dir/.git" ]] && git -C "$source_dir" cat-file -e "${rev}^{commit}" 2>/dev/null; then
        source_is_git=1
    elif [[ -f "$source_dir/crates/bern-gpui/src/chrome.rs" ]]; then
        :
    else
        fail "BERN_SOURCE_DIR=$source_dir does not contain a checkout of $rev"
    fi
else
    for candidate in \
        "${CARGO_HOME:-$HOME/.cargo}/git/checkouts"/bern-*/* \
        "${CARGO_HOME:-$HOME/.cargo}/git/checkouts"/Bern-*/*; do
        [[ -d "$candidate" ]] || continue
        base="$(basename "$candidate")"
        if [[ "$base" == "${rev:0:7}"* && -f "$candidate/crates/bern-gpui/src/chrome.rs" ]]; then
            source_dir="$candidate"
            break
        fi
    done
fi

read_source() {
    local path="$1"
    if [[ -n "$source_dir" ]]; then
        if [[ -n "$source_is_git" ]]; then
            git -C "$source_dir" show "${rev}:${path}" 2>/dev/null
        else
            cat "$source_dir/$path"
        fi
    else
        command -v curl >/dev/null 2>&1 || fail "curl is required when no local Bern checkout is available"
        local repo_path="${url#https://github.com/}"
        repo_path="${repo_path%.git}"
        curl -fsSL --max-time 30 "https://raw.githubusercontent.com/${repo_path}/${rev}/${path}"
    fi
}

chrome_rs="$(read_source crates/bern-gpui/src/chrome.rs)" \
    || fail "cannot read crates/bern-gpui/src/chrome.rs at Bern $rev"
grep -qF 'window.set_client_corner_radii(gpui::Corners::all(px(frame.corner)))' <<<"$chrome_rs" \
    || fail "Bern $rev lacks the compositor-owned CSD corner/shadow fix (set_client_corner_radii missing)"
if grep -qF 'gpui::BoxShadow' <<<"$chrome_rs"; then
    fail "Bern $rev still draws a client-side window shadow in chrome.rs"
fi
grep -qF 'window: &mut gpui::Window' <<<"$chrome_rs" \
    || fail "Bern $rev lacks the CSD content-geometry frame hook in chrome.rs"

window_rs="$(read_source crates/bern-gpui/vendor/gpui-pre/src/window.rs)" \
    || fail "cannot read crates/bern-gpui/vendor/gpui-pre/src/window.rs at Bern $rev"
grep -qF 'stylus_active: Cell<bool>' <<<"$window_rs" \
    || fail "Bern $rev lacks the stylus-proximity hidden-cursor state"
grep -qF 'PlatformInput::Stylus(stylus)' <<<"$window_rs" \
    || fail "Bern $rev does not track PlatformInput::Stylus for the hidden cursor"
grep -qF 'if !self.stylus_active.get() && self.cursor_hidden.replace(false)' <<<"$window_rs" \
    || fail "Bern $rev does not preserve the hidden cursor while the stylus is in proximity"
grep -qF 'test_stylus_proximity_keeps_hidden_cursor_when_mouse_exits' <<<"$window_rs" \
    || fail "Bern $rev lacks the stylus hidden-cursor regression test"

x11_tablet="$(read_source crates/bern-gpui/vendor/gpui-pre-linux/src/linux/x11/tablet.rs 2>/dev/null || true)"
[[ -n "$x11_tablet" ]] || fail "Bern $rev lacks the X11 XInput2 tablet-tool implementation"
grep -qF 'Wacom Serial IDs' <<<"$x11_tablet" \
    || fail "Bern $rev lacks X11 Wacom Serial IDs proximity handling"
grep -qF 'query_tablet_devices' <<<"$x11_tablet" \
    || fail "Bern $rev lacks X11 tablet valuator/device discovery"
grep -qF 'StylusPhase::ProximityOut' <<<"$x11_tablet" \
    || fail "Bern $rev lacks X11 stylus proximity-out events"

x11_client="$(read_source crates/bern-gpui/vendor/gpui-pre-linux/src/linux/x11/client.rs)" \
    || fail "cannot read crates/bern-gpui/vendor/gpui-pre-linux/src/linux/x11/client.rs at Bern $rev"
grep -qF 'PlatformInput::Stylus' <<<"$x11_client" \
    || fail "Bern $rev lacks X11 PlatformInput::Stylus dispatch"
grep -qF 'xinput_xi_get_property' <<<"$x11_client" \
    || fail "Bern $rev lacks X11 Wacom property reads"
grep -qF 'XIEventMask::PROPERTY' <<<"$x11_client" \
    || fail "Bern $rev does not select X11 device property events"

printf 'gpui dependency guard passed: Bern %s includes CSD frame, X11 stylus, and hidden-cursor fixes\n' "$rev"
