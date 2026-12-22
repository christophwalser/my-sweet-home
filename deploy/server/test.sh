#!/bin/sh
# Test of msh-install in a container: the service manager and the answer of the server are
# imitated. On the PC:
#   docker run --rm -v "${PWD}/deploy/server:/src:ro" debian:trixie-slim sh /src/test.sh
# Functions called by "check" (SC2317 in shellcheck before 0.11); plain file names
# shellcheck disable=SC2317,SC2329,SC2012
set -eu
[ -f /.dockerenv ] || { echo "run it in a container only" >&2; exit 1; }

tmp=$(mktemp -d)
export MSH_WAIT=2 MSH_READ=2
mkdir -p "$tmp/bin" /srv/msh/data
useradd --system msh-deploy
echo MSH_PORT=8480 > /etc/msh-server.env
echo home > /srv/msh/data/home

# The service: "start" keeps what the program of the installed version prints
cat > "$tmp/bin/systemctl" <<EOF
#!/bin/sh
echo "\$1" >> $tmp/calls
case "\$1" in
    start) sh /srv/msh/app/msh-server > $tmp/answer ;;
    stop) rm -f $tmp/answer ;;
esac
EOF
# The health of the server: what the program printed, nothing if it does not work
cat > "$tmp/bin/curl" <<EOF
#!/bin/sh
grep version $tmp/answer
EOF
printf '#!/bin/sh\necho "log of the service"\n' > "$tmp/bin/journalctl"
chmod 755 "$tmp/bin/"*
PATH="$tmp/bin:$PATH"

failed=0
check() {
    what=$1
    shift
    if "$@"; then echo "ok    $what"; else echo "FAIL  $what"; failed=1; fi
}
# A folder with a package: program that prints $1
package() {
    rm -rf "$tmp/p" && mkdir -p "$tmp/p/web/assets"
    echo "echo '$1'" > "$tmp/p/msh-server"
    echo "page $1" > "$tmp/p/web/index.html"
    echo script > "$tmp/p/web/assets/App-Dc_3-x.js"
}
install_it() {
    tar -C "$tmp/p" -czf "$tmp/p.tar.gz" "$@"
    sh /src/msh-install < "$tmp/p.tar.gz" > "$tmp/out" 2>&1
}
refused() { ! install_it "$@"; }
runs() { grep -q "$1" /srv/msh/app/msh-server && grep -q "$1" /srv/msh/app/web/index.html && grep -q "$1" "$tmp/answer"; }
nothing_left() { [ "$(ls /srv/msh | tr '\n' ' ')" = "$1" ]; }

package '{"version":"1.0"}'
check "the first package is installed" install_it msh-server web
check "  and runs" runs 1.0
check "  and its version is told" grep -q '"version":"1.0"' "$tmp/out"
check "  and nobody but root can change it" [ -z "$(find /srv/msh/app \( ! -user root -o -perm /022 \))" ]
check "  and the program can be run" [ -x /srv/msh/app/msh-server ]

package '{"version":"2.0"}'
check "the next package replaces it" install_it msh-server web
check "  and runs" runs 2.0
check "  and the one before is kept" grep -q 1.0 /srv/msh/app.old/msh-server
check "  and nothing else" nothing_left "app app.old data "

package '{"version":"3.0"}'
: > "$tmp/calls"
echo x > "$tmp/p/other"
check "a foreign file is refused" refused msh-server web other
rm "$tmp/p/other"
ln -s /etc/passwd "$tmp/p/web/link"
check "a symbolic link is refused" refused msh-server web
rm "$tmp/p/web/link"
ln "$tmp/p/msh-server" "$tmp/p/web/link"
check "a hard link is refused" refused msh-server web
rm "$tmp/p/web/link"
mkfifo "$tmp/p/web/pipe"
check "a device or pipe is refused" refused msh-server web
rm "$tmp/p/web/pipe"
echo x > "$tmp/x"
check "a path with .. is refused" refused -P --transform 's,^/.*/x$,web/../../x,' msh-server web "$tmp/x"
check "an absolute path is refused" refused -P msh-server web "$tmp/x"
check "a package without the page is refused" refused msh-server
check "a package without the program is refused" refused web
echo garbage > "$tmp/garbage"
check "what is no package is refused" sh -c "! sh /src/msh-install < $tmp/garbage 2>/dev/null"
# shellcheck disable=SC2016 # expanded by the inner shell
check "who sends nothing is not waited for" sh -c 'mkfifo $1/silent; sleep 6 > $1/silent & timeout 5 sh /src/msh-install < $1/silent 2>/dev/null; [ $? -eq 1 ]' sh "$tmp"
check "  and the server went on all the time" [ ! -s "$tmp/calls" ]
check "  and still is the one before" runs 2.0
check "  and nothing is left over" nothing_left "app app.old data "

package 'does not answer'
check "a version that does not answer is taken back" refused msh-server web
check "  and the one before runs again" runs 2.0
check "  and the log of the service is shown" grep -q "log of the service" "$tmp/out"
check "  and nothing is left over" nothing_left "app data "

check "the homes were not touched" [ "$(cat /srv/msh/data/home)" = home ]
exit $failed
