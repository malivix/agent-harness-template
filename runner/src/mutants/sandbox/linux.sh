# Runs in user, mount, network and process spaces of its own. The arguments are the number of folders
# that stay writable, these folders, the working folder and the program with its arguments.
count=$1
shift
mount --make-rprivate /
open=
while [ "$count" -gt 0 ]; do
    mount --bind "$1" "$1"
    open="$open
$1"
    shift
    count=$((count - 1))
done
# Each mount has to be named: a read-only `/` leaves the disks below it writable. A flag that the
# system has locked must be given again.
while read -r _ place _ flags _; do
    place=$(printf '%b' "$place")
    case "$place" in /proc | /proc/* | /sys | /sys/*) continue ;; esac
    case "$open
" in *"
$place
"*) continue ;; esac
    case ",$flags," in *,ro,*) continue ;; esac
    keep=
    for flag in nosuid nodev noexec noatime nodiratime relatime; do
        case ",$flags," in *",$flag,"*) keep="$keep,$flag" ;; esac
    done
    mount -o "remount,bind,ro$keep" "$place"
done </proc/self/mounts
mount -t proc proc /proc
ip link set lo up 2>/dev/null || true
cd "$1"
shift
exec "$@"
