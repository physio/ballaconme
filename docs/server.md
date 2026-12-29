# The colleagues' server: deployment and operations

The runbook of the colleagues' server ([ADR 0033](adr/0033-shared-analysis-server.md), section 8):
how it is deployed on the product owner's virtual machine, and how keys, analyses, backups and
updates are handled. The code is in `apps/server` ([architecture](architecture.md#the-colleagues-server)),
the deployment files in [`deploy/server/`](../deploy/server).

In the commands, `<vm-ip>` is the machine's public IPv4 address (`192.0.2.1` in the examples),
`<ip-with-dashes>` the same with dashes (`192-0-2-1`), and `<name>` the server's public name,
`ballaconme.<ip-with-dashes>.sslip.io`. Never commit the real values.

## What runs where

```
 teachers' apps ──HTTPS 443──► caddy (caddy:2, 128 MB) ──HTTP 8080──► server (ballaconme-server, 384 MB)
 Let's Encrypt  ──HTTP 80────►   certificate, HSTS,     (Compose        /data     index.sqlite3, analyses/
                                 no access log           network only)  /backups  nightly copies
```

- **The machine.** Oracle Cloud, Milan, `VM.Standard.E2.1.Micro`: x86-64, 1/8 OCPU (2 vCPUs),
  951 MiB of memory and 2 GB of swap, Ubuntu 26.04, Docker and Docker Compose from Ubuntu's
  packages. The `ubuntu` user is not in the `docker` group, so Docker commands need `sudo`.
- **Its neighbours**, which must not be disturbed: an MQTT broker (`/opt/mosquitto`, container
  `mosquitto`, port 8883) and `keepalive.timer`, a low-priority CPU load every hour that keeps
  Oracle from reclaiming an idle machine.
- **The deployment** lives in `/opt/ballaconme`: `compose.yaml`, `Caddyfile`, `.env`, the backup
  timer's units, `data/` and `backups/`.
- **The image** `ghcr.io/physio/ballaconme-server:<version>` is built by GitHub Actions
  (`.github/workflows/server-image.yml`) on a `server-v*` tag. The machine never compiles Rust.

## Prerequisites

1. **An image.** The `server-v<version>` tag is pushed, and the *Server image* workflow pushed
   `ghcr.io/physio/ballaconme-server:<version>` and `:latest`. The tag must match `version` in
   `apps/server/Cargo.toml`, or the workflow fails. See [Releasing the server](#releasing-the-server).
2. **The package is public.** A package pushed by a workflow starts private. Once, on GitHub:
   *Your profile → Packages → ballaconme-server → Package settings → Change visibility → Public*.
   The image holds no secret and no content (it is built from this public repository), and a
   public package needs no token on the machine, none to rotate and none to leak. Check from any
   computer, without logging in: `docker pull ghcr.io/physio/ballaconme-server:<version>`.

   If the package must stay private, log the machine in with a classic personal access token
   that has only `read:packages`: `sudo docker login ghcr.io -u physio` (the password is the
   token). It lands in `/root/.docker/config.json`; it expires, and pulls fail when it does.
3. **SSH access** to the machine as `ubuntu`.

## Opening ports 80 and 443

Oracle blocks incoming traffic twice: in the subnet's security list and in the machine's
`iptables`. Port 80 is needed too: Let's Encrypt checks it (HTTP-01), and Caddy redirects it to
HTTPS.

### The security list (Oracle Cloud)

In the console: *Networking → Virtual cloud networks →* the machine's VCN *→ Subnets →* its subnet
*→ Security →* the security list (usually *Default Security List for …*) *→ Security rules → Add
Ingress Rules*. Add two rules, both:

- Stateless: off; Source type: CIDR; Source CIDR: `0.0.0.0/0`; IP protocol: TCP;
- Source port range: empty (all); Destination port range: `80` for one, `443` for the other;
- Description: `Ballaconme HTTP (certificate)` and `Ballaconme HTTPS`.

The rule for 8883 and the one for SSH stay as they are. If the machine's VNIC uses a network
security group, add the same two rules there instead.

With the `oci` CLI, mind that `security-list update` **replaces** every ingress rule, so read the
list, add to it and write it whole. The CLI prints rules in kebab case and reads them in camel
case, hence the conversion:

```sh
INSTANCE=<instance-ocid>
SUBNET=$(oci compute instance list-vnics --instance-id "$INSTANCE" --query 'data[0]."subnet-id"' --raw-output)
oci network subnet get --subnet-id "$SUBNET" --query 'data."security-list-ids"'   # pick the list
LIST=<security-list-ocid>
oci network security-list get --security-list-id "$LIST" --query 'data."ingress-security-rules"' > ingress-before.json
jq 'def camel: gsub("-(?<c>[a-z])"; .c | ascii_upcase);
    def keys_to_camel: if type == "object" then with_entries(.key |= camel | .value |= keys_to_camel)
                       elif type == "array" then map(keys_to_camel) else . end;
    keys_to_camel + [
      {source: "0.0.0.0/0", sourceType: "CIDR_BLOCK", protocol: "6", isStateless: false,
       description: "Ballaconme HTTP (certificate)", tcpOptions: {destinationPortRange: {min: 80, max: 80}}},
      {source: "0.0.0.0/0", sourceType: "CIDR_BLOCK", protocol: "6", isStateless: false,
       description: "Ballaconme HTTPS", tcpOptions: {destinationPortRange: {min: 443, max: 443}}}
    ]' ingress-before.json > ingress-after.json
oci network security-list update --security-list-id "$LIST" --ingress-security-rules file://ingress-after.json --force
oci network security-list get --security-list-id "$LIST" --query 'data."ingress-security-rules"[].{port: "tcp-options"."destination-port-range".min, from: source}' --output table
```

Keep `ingress-before.json`: writing it back undoes the change.

### The machine's iptables

Oracle's Ubuntu images end the `INPUT` chain with a `REJECT` (saved in
`/etc/iptables/rules.v4`, loaded at boot by `netfilter-persistent`). **The ports Docker publishes
do not go through `INPUT`**: Docker rewrites their destination to the container in `PREROUTING`,
so they go through `FORWARD`, where Docker adds its own `ACCEPT` rules. This is why the broker's
port 8883 works with no `INPUT` rule, and why Caddy's 80 and 443 need none either. Check, after
the first start:

```sh
sudo iptables -t nat -S DOCKER        # DNAT rules for 80, 443 and 8883
sudo iptables -S DOCKER               # ACCEPT rules for the containers' 80, 443 and 8883
```

Only if Caddy ever runs outside Docker (or with `network_mode: host`) does `INPUT` need the
rules. Then insert them before the `REJECT` and persist them **by editing the saved file**, not
with `netfilter-persistent save`, which would also save Docker's own chains and restore stale
copies of them at the next boot:

```sh
sudo iptables -I INPUT -p tcp -m state --state NEW -m tcp --dport 80 -j ACCEPT
sudo iptables -I INPUT -p tcp -m state --state NEW -m tcp --dport 443 -j ACCEPT
# In /etc/iptables/rules.v4, after the line for --dport 22, add the same two lines:
#   -A INPUT -p tcp -m state --state NEW -m tcp --dport 80 -j ACCEPT
#   -A INPUT -p tcp -m state --state NEW -m tcp --dport 443 -j ACCEPT
sudo iptables-restore --test /etc/iptables/rules.v4 && echo "rules.v4 is valid"
```

## First start

On the machine, with the version of the image (here `0.1.0`):

```sh
TAG=server-v0.1.0
sudo install -d -m 0755 /opt/ballaconme
cd /opt/ballaconme
for file in compose.yaml Caddyfile .env.example ballaconme-backup.service ballaconme-backup.timer; do
  sudo curl -fsSL -o "$file" "https://raw.githubusercontent.com/physio/ballaconme/$TAG/deploy/server/$file"
done
sudo cp .env.example .env
sudo chmod 600 .env
sudo nano .env          # the name, the email, BALLACONME_SERVER_VERSION=0.1.0
# The server runs as uid 65532: it owns its data, and writes the backups.
sudo install -d -o 65532 -g 65532 -m 0755 data backups
sudo docker compose pull
sudo docker compose up -d
sudo docker compose ps        # server: healthy; caddy: running
sudo docker compose logs caddy | grep -iE 'certificate obtained|error'
```

`.env` holds:

| Variable | Value |
|---|---|
| `BALLACONME_PUBLIC_HOST` | `ballaconme.<ip-with-dashes>.sslip.io` |
| `ACME_EMAIL` | the product owner's email, for the certificate authorities' account (ZeroSSL, the fallback, needs one) |
| `BALLACONME_SERVER_VERSION` | the image's version, such as `0.1.0` |
| `BALLACONME_QUOTA_GB` | `20` (gigabytes of analyses; `507` beyond) |

### The certificate check

```sh
curl -I https://<name>/
```

answers `HTTP/2 200` with `strict-transport-security: max-age=31536000`. The issuer and the dates:

```sh
curl -svI https://<name>/ 2>&1 | grep -E 'issuer|expire date'
```

`http://<name>/` answers `308` towards `https://`. In a browser `https://<name>/` shows the
server's page.

The first issuance may be refused by Let's Encrypt's weekly limit for the `sslip.io` domain,
which every sslip.io user shares: Caddy then tries ZeroSSL, and retries both with a growing delay.
`sudo docker compose logs -f caddy` shows it. Renewals are not limited.

## Access keys

Make a key for a teacher; the label is the initials and the school, never a full name
(decision 4):

```sh
cd /opt/ballaconme
sudo docker compose exec server ballaconme-server keys create --label "MG – Liceo X"
```

It prints the **invitation** `https://<name>/#<key>` once; the server keeps only its hash. Send it
to the teacher with the Italian note of ADR 0033 section 9 (`docs/guida-rapida.md`): the teacher
pastes it in the app's *Server dei colleghi* dialog.

```sh
sudo docker compose exec server ballaconme-server keys list
sudo docker compose exec server ballaconme-server keys revoke <id>                    # the uploads stay
sudo docker compose exec server ballaconme-server keys revoke <id> --delete-uploads   # and they go
sudo docker compose exec server ballaconme-server keys forget <id>                    # revokes, erases the label
```

A revoked key's label is forgotten at the latest a year after the revocation (section 9).

## Analyses

```sh
sudo docker compose exec server ballaconme-server analyses list                # most recent first
sudo docker compose exec server ballaconme-server analyses list --key <id>     # uploaded by a key
sudo docker compose exec server ballaconme-server analyses list --hidden
sudo docker compose exec server ballaconme-server analyses hide <analysis-key> # never listed or served
sudo docker compose exec server ballaconme-server analyses show <analysis-key>
sudo docker compose exec server ballaconme-server analyses delete <analysis-key>
sudo docker compose exec server ballaconme-server stats
```

A hidden analysis is not uploaded again; a deleted one may be.

## Backups

### Nightly, on the machine

`ballaconme-backup.timer` runs `ballaconme-server backup /backups` every night at 03:30 UTC: an
online copy of the index, `backups/index-<UTC instant>.sqlite3`, and a copy of the analysis files
the folder does not hold yet, `backups/analyses/`. Index copies older than 7 days are deleted.
Install it once:

```sh
cd /opt/ballaconme
sudo cp ballaconme-backup.service ballaconme-backup.timer /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now ballaconme-backup.timer
sudo systemctl start ballaconme-backup.service       # a first backup now
systemctl list-timers ballaconme-backup.timer
journalctl -u ballaconme-backup.service -n 20
```

The analysis files of the backup are never deleted, so the backup takes as much disk as the
analyses: at the full quota of 20 GB, 40 GB of the 43 GB free. Lower `BALLACONME_QUOTA_GB` before
the disk gets that full. A deleted analysis stays in `backups/analyses/`; delete it there too when
it must go (`sudo find /opt/ballaconme/backups/analyses -name '<analysis-key>.json.gz' -delete`).

### Weekly, to the product owner's PC

The index matters most: losing it means new invitations for everyone (decision 10).
[`deploy/server/fetch-backup.ps1`](../deploy/server/fetch-backup.ps1) copies the newest index copy
to the PC with `scp`, checks it is an SQLite file, keeps the newest 12 and logs each run to
`fetch-backup.log`. It needs Windows' OpenSSH client and the SSH key the machine accepts. Try it
once by hand:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File C:\Ballaconme\fetch-backup.ps1 -HostName <name>
```

then schedule it for every Monday, run as soon as possible after a missed start:

```powershell
$action = New-ScheduledTaskAction -Execute 'powershell.exe' `
  -Argument '-NoProfile -ExecutionPolicy Bypass -File C:\Ballaconme\fetch-backup.ps1 -HostName <name>'
$trigger = New-ScheduledTaskTrigger -Weekly -DaysOfWeek Monday -At 9am
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -RunOnlyIfNetworkAvailable
Register-ScheduledTask -TaskName 'Ballaconme server backup' -Action $action -Trigger $trigger -Settings $settings
```

The copies land in `Documents\Ballaconme\server-backups` (`-Destination` changes it). The task
runs as the logged-in user; Task Scheduler shows a failed run as result `0x1`.

### Restoring

On the machine (the newest copy is there; else copy one from the PC to `backups/` with `scp`):

```sh
cd /opt/ballaconme
sudo docker compose stop server
ls -t backups/index-*.sqlite3 | head -n 3                 # pick one
sudo mv data data.broken                                  # keep it until the restore works
sudo install -d -o 65532 -g 65532 -m 0755 data
sudo cp backups/index-<UTC instant>.sqlite3 data/index.sqlite3
sudo cp -r backups/analyses data/analyses
sudo chown -R 65532:65532 data
sudo docker compose start server
sudo docker compose logs server | tail -n 5
sudo docker compose exec server ballaconme-server stats
```

At start the server forgets index rows whose file is missing and deletes files the index does
not know, so the folder matches the index restored. Keys made after the copy are lost: make them
again and send new invitations. Analyses shared after it are shared again by the apps that
studied them.

## Updates

### Releasing the server

1. Raise `version` in `apps/server/Cargo.toml` in the work of an issue, merged as usual.
2. On `main`: `git tag server-v<version> && git push origin server-v<version>`.
3. The *Server image* workflow checks the tag against the version, builds and tests the image
   (alone and with Caddy) and pushes `:<version>` and `:latest`. Run by hand on the tag, it
   pushes again.

### On the machine

```sh
cd /opt/ballaconme
sudo sed -i 's/^BALLACONME_SERVER_VERSION=.*/BALLACONME_SERVER_VERSION=<version>/' .env
# When the release changed them, fetch compose.yaml and Caddyfile of the new tag as in the first start.
sudo docker compose pull
sudo docker compose up -d
sudo docker compose ps
sudo docker image prune -f
```

`pull` also brings the newest `caddy:2`. Going back is the same with the previous version. Caddy
renews the certificate by itself, and Ubuntu's unattended upgrades stay on.

## Logs

```sh
sudo docker compose logs --since 1h server
sudo docker compose logs -f caddy
```

The server writes one line per request: the time, the method, the route template, the status, the
problem code and the duration; never an address, a key, a key id, a label or a title. Caddy writes
no access log (the `Caddyfile` has no `log` directive), only its own events, such as certificates;
keep it at its default level, since at `DEBUG` it writes client addresses. Docker keeps 3 files of
10 MB per container.

## Memory

The machine has 951 MiB. Measured before the deployment: about 280 MB used by the system and
3.5 MB by the broker. The budget: Caddy about 40 MB (limit 128 MB, `GOMEMLIMIT=100MiB`), the
server about 10 MB idle and at most about 250 MB while it checks the one upload it accepts at a
time (limit 384 MB; `MALLOC_ARENA_MAX=2`). The 2 GB of swap absorb a peak.

```sh
free -m
sudo docker stats --no-stream
sudo docker inspect --format '{{.State.OOMKilled}} {{.RestartCount}}' ballaconme-server-1
```

`OOMKilled true` means the limit was hit: Docker restarts the container (`unless-stopped`) and the
app retries the upload later.

## When sslip.io fails: the fallbacks

If sslip.io stops resolving, the apps find the server unreachable and play as without it.

- **A nip.io name.** Set `BALLACONME_PUBLIC_HOST=ballaconme.<ip-with-dashes>.nip.io` in `.env` and
  `sudo docker compose up -d`. Caddy gets a certificate for the new name.
- **A certificate for the IP address.** Let's Encrypt issues 6-day certificates for an IP address
  with the `shortlived` profile; Caddy renews them, but a renewal failing for a few days breaks the
  server. Set `BALLACONME_PUBLIC_HOST=<vm-ip>` and add to the site block of the `Caddyfile`:

  ```
  tls {
  	issuer acme {
  		profile shortlived
  	}
  }
  ```

  then `sudo docker compose up -d --force-recreate caddy`.

Either way the host is in every invitation and the server keeps only the keys' hashes: make a new
key for every teacher, send the new invitations, then revoke the old keys. A domain (about €10 a
year) ends the dependency on a wildcard-DNS service (decision 7).

## Testing from a school network

Before inviting teachers (decision 7), on a school computer, on the school's network:

1. `nslookup <name>` in a command prompt answers `<vm-ip>`. No answer, or another address, means
   the school's DNS filter blocks sslip.io: try a nip.io name, else the school needs a domain.
2. A browser opens `https://<name>/` without a warning and shows the server's page. The padlock's
   certificate is issued by Let's Encrypt or ZeroSSL. Another issuer means the school's firewall
   inspects TLS: the app then works only if the firewall's certificate is in Windows' store, as it
   usually is on the school's own computers.
3. In the app, *Server dei colleghi*: paste an invitation (a test key, revoked afterwards). It says
   it is connected. Prepare a short YouTube video twice on two computers: the second takes the
   analysis from the server.

From the development laptop, the same with `curl`:

```sh
curl -I https://<name>/
curl -H "Authorization: Bearer <key>" https://<name>/v1/status
```
