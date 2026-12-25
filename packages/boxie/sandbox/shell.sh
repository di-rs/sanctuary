#!/bin/bash
set -eu
# A saved box holds only what its runs put there. The shell reads nothing from it at
# startup, so a full or damaged box still opens a terminal.
if [ -n "${BOXIE_BOX:-}" ]; then
  HISTFILE=/tmp/.shish_history
else
  HISTFILE=/workspace/.shish_history
  cp -R /opt/fixtures/. /workspace/
fi
export HISTFILE
cat > /tmp/shishrc <<'RC'
export HOME=/workspace
export PATH=/opt/artifact:/usr/local/bin:/usr/bin:/bin
export PS1='\[\e]133;A\a\]\[\e[1m\]\w\[\e[0m\] $ \[\e]133;B\a\]'
export PS0=$'\e]133;C\a'
export PS2='\[\e]133;C\a\]> '
# Let uploaded executables override shell builtins with the same names.
. /opt/boxie/artifact-builtins.bash
RC
# Boxie enforces absolute, inactivity, and disconnect deadlines independently.
exec shish --bash --system-utilities --rcfile /tmp/shishrc -i
