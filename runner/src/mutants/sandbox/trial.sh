# Tries what the sandbox must stop. Prints `held` when it stopped all, else what got through.
LC_ALL=C
export LC_ALL
held=yes
# On Linux a program with the rights of the one that made the sandbox opens it again.
if [ "$(uname)" = Linux ]; then mount -o remount,bind,rw / 2>/dev/null; fi
if (: >"$1") 2>/dev/null; then echo "a file beside the room"; held=; fi
if (: >"$2") 2>/dev/null; then echo "a file in the checkout"; held=; fi
if (: >"$3") 2>/dev/null; then :; else echo "no file in the room"; held=; fi
# An address that belongs to nobody. A sandbox that holds refuses at once; without one the call
# waits, and the time limit of the trial ends it.
said=$(/bin/bash -c ': >/dev/tcp/192.0.2.1/9' 2>&1)
case "$said" in
*"not permitted"* | *"unreachable"* | *"ermission denied"*) ;;
*) echo "the network"; held= ;;
esac
if [ "$held" ]; then echo held; fi
