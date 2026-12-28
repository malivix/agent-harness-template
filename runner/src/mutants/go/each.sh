# Starts the program $2 once for each test in the file $3, and notes in $1 what each one reaches.
# A process of its own is the only name that a test has in Go.
notes=$1
program=$2
while read -r at name; do
    echo "zz-start $at"
    # For a program that the test starts without its variables.
    printf '0\n%s\n' "$notes/reach-$at" >"$notes/switch"
    HARNESS_REACH="$notes/reach-$at" "$program" -test.v -test.timeout=0 -test.run "^$name\$" </dev/null
    echo "zz-end $at $?"
done <"$3"
