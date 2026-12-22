#!/bin/sh
# Sets up the server in a Debian container, once, as root, from the unpacked folder:
#   sh setup.sh https://<name> <address of the reverse proxy> [--port N] [--key '<public key>']
# With --key that key may hand over new versions through SSH, and can do nothing else. Running
# it again changes these settings and leaves the homes alone.
set -eu
umask 022

usage() {
    [ $# -eq 0 ] || echo "setup.sh: $1" >&2
    echo "usage: sh setup.sh https://<name> <address of the reverse proxy> [--port N] [--key '<public key>']" >&2
    exit 1
}
[ "$(id -u)" -eq 0 ] || usage "must run as root"
[ $# -ge 2 ] || usage
origin=$1
proxy=$2
shift 2
port=8480
key=
while [ $# -gt 0 ]; do
    [ $# -ge 2 ] || usage "$1 needs a value"
    case "$1" in
        --port) port=$2 ;;
        --key) key=$2 ;;
        *) usage "unknown option $1" ;;
    esac
    shift 2
done
# These go into files that programs read as root: nothing but the expected characters
printf '%s\n' "$origin" | grep -Eqx 'https://[A-Za-z0-9.-]+(:[0-9]+)?' ||
    usage "the address must look like https://homes.example.org"
printf '%s\n' "$proxy" | grep -Eqx '[0-9a-fA-F.:]+' || usage "the proxy is given by its IP address"
printf '%s\n' "$port" | grep -Eqx '[0-9]{4,5}' || usage "the port is a number from 1024"
if [ -n "$key" ]; then
    [ "$(printf '%s\n' "$key" | wc -l)" -eq 1 ] || usage "the key is one line"
    printf '%s\n' "$key" | grep -Eqx 'ssh-ed25519 [A-Za-z0-9+/=]+( [A-Za-z0-9@._ -]*)?' ||
        usage "the key must be a public key that starts with ssh-ed25519"
fi

cd "$(dirname "$0")"
apt-get update -q
# The font is the one of the exports; curl asks the new version whether it runs
DEBIAN_FRONTEND=noninteractive apt-get install -yq --no-install-recommends \
    curl fonts-liberation openssh-server sudo

id msh > /dev/null 2>&1 ||
    useradd --system --home-dir /srv/msh --shell /usr/sbin/nologin msh
id msh-deploy > /dev/null 2>&1 ||
    useradd --system --home-dir /var/lib/msh-deploy --shell /bin/sh msh-deploy
# Without a password, but not locked: a locked user cannot use a key either
usermod -p '*' msh-deploy

mkdir -p /srv/msh /var/lib/msh-deploy/.ssh
install -d -o msh -g msh -m 750 /srv/msh/data
printf 'MSH_PORT=%s\nMSH_ARGS=--origin %s --client %s\n' "$port" "$origin" "$proxy" \
    > /etc/msh-server.env
install -m 755 msh-install /usr/local/sbin/msh-install
install -m 644 msh-server.service /etc/systemd/system/msh-server.service
systemctl daemon-reload
systemctl enable msh-server

# The key starts msh-install and nothing else; all files are root's, so it cannot change that
keys=/var/lib/msh-deploy/.ssh/authorized_keys
if [ -n "$key" ]; then
    printf 'restrict,command="sudo -n /usr/local/sbin/msh-install" %s\n' "$key" > "$keys"
    printf 'msh-deploy ALL=(root) NOPASSWD: /usr/local/sbin/msh-install ""\n' > /etc/sudoers.d/msh-deploy
    chmod 440 /etc/sudoers.d/msh-deploy
    visudo -cqf /etc/sudoers.d/msh-deploy
    systemctl enable --now ssh
else
    rm -f "$keys" /etc/sudoers.d/msh-deploy
fi

# The version in this package, checked and started like every update
/usr/local/sbin/msh-install < msh-server.tar.gz
echo "My Sweet Home runs on port $port. Next: the name in the reverse proxy (SETUP.md)."
