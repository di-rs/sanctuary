#!/bin/bash
set -eu
cp -R /opt/fixtures/. /workspace/
# This startup file is inside the disposable filesystem, never on the host.
cat > /workspace/.shishrc <<'RC'
export HOME=/workspace
export PATH=/opt/artifact:/usr/local/bin:/usr/bin:/bin
export PS1='\[\e]133;A\a\]\[\e[1m\]\w\[\e[0m\] $ \[\e]133;B\a\]'
export PS0=$'\e]133;C\a'
export PS2='\[\e]133;C\a\]> '
export HISTFILE=/workspace/.shish_history
# Let uploaded executables override shell builtins with the same names.
. /opt/boxie/artifact-builtins.bash
RC
# Boxie enforces absolute, inactivity, and disconnect deadlines independently.
exec shish --bash --system-utilities --rcfile /workspace/.shishrc -i
