# The browser version in a container on Proxmox

Shows and edits homes at `https://<name>` in the home network and the VPN. There is no login:
whoever reaches the page can change and delete homes, so the name must never be reachable from
the internet.

## 1. Build on the PC

Docker Desktop must run.

```powershell
.\scripts\build-server.ps1
```

## 2. Create the container (web interface of Proxmox)

1. Storage `local` > CT Templates > Templates: download `debian-13-standard`.
2. Create CT: a free ID, host name `msh`, **Unprivileged container** and **Nesting** on, a
   password; template from step 1; disk 8 GB; 2 cores; memory 2048 MB, swap 512 MB; network
   `vmbr0` with a fixed IPv4 address (with `/24`) and the gateway of the home network.
3. Start it, and include it in the backup of Proxmox: it holds the homes.

## 3. Install

On the PC:

```powershell
scp target-linux\msh-setup.tar.gz root@<Proxmox>:/root/
```

In the shell of the Proxmox host:

```sh
pct push <ID> /root/msh-setup.tar.gz /root/msh-setup.tar.gz
pct exec <ID> -- tar -C /root -xzf /root/msh-setup.tar.gz
pct exec <ID> -- sh /root/msh-setup/setup.sh https://<name> <address of nginx>
```

It ends with the version that runs. `status=226/NAMESPACE` in the messages means that Nesting is
off. `--port N` takes another port than 8480.

## 4. Furniture and textures

The server starts without a catalog. Homes bring the furniture that is saved in them; to place new
pieces it needs libraries. On the PC, collect those of Sweet Home 3D and of My Sweet Home:

```powershell
tar -cf msh-libraries.tar -C "$env:APPDATA\eTeks\Sweet Home 3D" furniture textures
tar -cf msh-catalog.tar -C "$env:ProgramFiles\Sweet Home 3D\lib" Furniture.jar Textures.jar
scp msh-libraries.tar msh-catalog.tar root@<Proxmox>:/root/
```

In the shell of the Proxmox host:

```sh
pct push <ID> /root/msh-libraries.tar /root/msh-libraries.tar
pct push <ID> /root/msh-catalog.tar /root/msh-catalog.tar
pct exec <ID> -- mkdir -p /srv/msh/data/libraries /srv/msh/data/catalog
pct exec <ID> -- tar -C /srv/msh/data/libraries -xf /root/msh-libraries.tar
pct exec <ID> -- tar -C /srv/msh/data/catalog -xf /root/msh-catalog.tar
pct exec <ID> -- chown -R msh:msh /srv/msh/data/libraries /srv/msh/data/catalog
pct exec <ID> -- systemctl restart msh-server
```

Later ones can be added in the browser (**Import…** in the catalog). The online catalogs need
access to the internet from the container.

The libraries stay in the own network: many of their licenses do not allow passing them on.

## 5. Updates with one command (optional)

A key of its own can hand over new versions and do nothing else: no shell, no files, no other
command. The Proxmox host is not involved. Make it on the PC, outside of the repository:

```powershell
ssh-keygen -t ed25519 -f $HOME\.ssh\msh-deploy -C msh-deploy
```

Run step 3 again with it (the homes stay as they are):

```sh
pct exec <ID> -- sh /root/msh-setup/setup.sh https://<name> <address of nginx> --key '<content of msh-deploy.pub>'
```

From then on, on the PC:

```powershell
.\scripts\deploy-server.ps1 -Target <address of the container> -Key $HOME\.ssh\msh-deploy
```

The address and the key can be written to `deploy\server\local.json`, which git ignores. A
version that does not answer is taken back. Open homes keep their unsaved changes, and their
pages offer to reload. Without the key, repeat step 3 for a new version.

To take the key back, run `setup.sh` without `--key`.

## 6. Name in nginx

Use `nginx.conf` as a template, with the certificate of the other internal pages, then
`nginx -t` and `systemctl reload nginx` (or `nginx -s reload`). In Nginx Proxy Manager: a proxy
host to `http://<address of the container>:8480` with **Websockets Support** and **HTTP/2
Support** on, the certificate, an access list for the home network and the VPN, and under
Advanced `client_max_body_size 1g;`. The name must resolve at home and through the VPN like the
other internal names.

## 7. Check

- `https://<name>/` shows the list of homes, without a certificate warning. A 403 for the whole
  page means that nginx comes from another address than the one given to `setup.sh`, or that the
  PC is not in an allowed network.
- Uploading a home works. "The file is too large" means that `client_max_body_size` is missing.
- `http://<address of the container>:8480/` on the PC is refused (403): only nginx may connect.
- On the phone the address shows the viewer: plan, 3D view and virtual visit, without editing. "Add
  to home screen" › "Install" in the menu of Chrome makes it an app of its own.
- On the phone **without** Wi-Fi and VPN the name must not show the page.

## 8. Connect Claude (optional)

Claude Code on a PC in the home network or the VPN can work on the homes of the server:

```powershell
claude mcp add --transport http --scope user my-sweet-home-server https://<name>/mcp
```

`claude mcp list` shows whether it is connected. Then ask, for example: "List the homes on
my-sweet-home-server". Browsers that have the home open show each change at once.

- Claude can create, change and save homes and import files of the PC. It cannot delete, rename or
  replace homes. There is no login here either: every program that reaches the name can do the same.
- For an image of the 3D view the home must be open in the full editor of a browser. The image of
  the plan always works.
- The chat on claude.ai and in the phone app cannot connect: their connectors come from the
  internet. Do not open the name for them.
- `nginx.conf` needs nothing more. In Nginx Proxy Manager neither: the server tells nginx to pass
  answers on at once.

## Where things are

| In the container | |
|---|---|
| `/srv/msh/data/homes` | The homes, one `.sh3d` file each |
| `/srv/msh/data/backup` | The previous file of a replaced or deleted home (one each) |
| `/srv/msh/data/recovery` | Unsaved changes |
| `/srv/msh/data/libraries` | Libraries in `furniture` (`.sh3f`) and `textures` (`.sh3t`); add them in the browser, or copy them here and restart the service |
| `/srv/msh/data/tmp` | Files for imports, deleted after a day, and what undo in the libraries needs |
| `/srv/msh/data/catalog` | `Furniture.jar` and `Textures.jar` of Sweet Home 3D |
| `/srv/msh/app`, `app.old` | The installed version and the one before |
| `/etc/msh-server.env` | Address, proxy and port |

**Getting a home back:** the start page has no button for `backup`. Copy the file to the PC and
upload it. Exchange homes through the start page only, not by copying files into `homes`: unsaved
changes the server still has for that home would come back on top of the copied file.

`journalctl -u msh-server` shows the messages, `systemctl restart msh-server` starts it again.
