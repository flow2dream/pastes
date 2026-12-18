#!/bin/bash
# Source this file from a packaging or launch script. An ad hoc signature is
# tied to the executable, so label trial releases unambiguously in Privacy.
trial_project="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
trial_version="$(awk -F'"' '/^version =/ { print $2; exit }' "$trial_project/Cargo.toml")"
if [[ ! "$trial_version" =~ ^[0-9]+(\.[0-9]+){0,2}$ ]]; then
    echo 'Missing or invalid trial version.' >&2
    exit 2
fi
trial_name="Pastes Rust $trial_version"
trial_id="com.pastes.app.pastes.rust.trial.$trial_version"
trial_app="$trial_project/build/Release/$trial_name.app"
