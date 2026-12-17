#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.."
status=0
if grep -rnE 'App::new\(Config::default\(\)' monkeyshell/src --include='*.rs'; then
    echo "tests must build apps through test_support::test_app"
    status=1
fi
if grep -rnE 'Pty::spawn\(' monkeyshell_pty/tests monkeyshell/src --include='*.rs'; then
    echo "tests must spawn /bin/sh through spawn_spec"
    status=1
fi
exit $status
