# y3p-server

An optional sync server for [y3p](https://y3p.app), for you and people you trust. It is one program with one SQLite database, and runs as a [Docker image](https://github.com/NamesMT/y3p/pkgs/container/y3p-server) or directly on Linux.

It keeps encrypted vaults and cannot open them. Whoever runs it can see [connections and details of the files](#what-it-can-see), and can delete them. So everybody still needs a recovery kit and an encrypted backup of their own.

[Install](#install) · [Connect](#connect-your-first-device) · [If it is down](#if-it-is-down) · [Commands](#commands) · [Back up](#back-up) · [Restore](#restore) · [Update](#update)

## Install

You need:

- **A computer that stays on**, with Linux on an Intel, AMD or ARM processor.
- **A name for it, such as `sync.example.org`** (optional, but recommended). Your devices connect only with HTTPS, and a certificate needs a name. Without one, only the apps on the same computer can use the server, at `http://127.0.0.1:8420`: take home-hosted or the direct binary for that.
- **With a name, ports 80 and 443**, open to the internet. At home, your router forwards them to the computer.

> [!TIP]
> Does your internet address change now and then? [home-hosted](https://github.com/NamesMT/home-hosted) can keep your name pointed at it, with [dynamic DNS](https://github.com/NamesMT/home-hosted/blob/main/docs/DDNS.md) for Cloudflare, DuckDNS and others. That works with each of the ways below.

Then choose one way:

| | What it does for you |
|---|---|
| **[With home-hosted](#with-home-hosted)** | Runs the server and gives it HTTPS, with a control panel in the browser. Needs Node.js |
| **[With Docker Compose](#with-docker-compose)** | Runs the server and gives it HTTPS, from two small files. Needs Docker |
| **[Direct binary](#direct-binary)** | Only the program: you start it, and set up HTTPS yourself |

## With home-hosted

[home-hosted](https://github.com/NamesMT/home-hosted) is our control panel for what you run at home. It keeps the server running, shows its log, and gives it a name with HTTPS. It needs [Node.js](https://nodejs.org/) 24 or later.

1. Unpack the program for Linux from a [release](https://github.com/NamesMT/y3p/releases) and put `y3p-server` into a folder, here `~/y3p`.
2. Start home-hosted, and add the server:

   ```sh
   npx home-hosted up
   npx home-hosted add y3p --port 8420 --autostart --cwd ~/y3p --set health.mode=http --set health.http.path=/v1/info -- ~/y3p/y3p-server serve --data ~/y3p/data --proxy 127.0.0.1
   npx home-hosted start y3p
   ```

3. Give it its name, with your own name and e-mail address. Without a name, skip this step:

   ```sh
   npx home-hosted proxy install
   npx home-hosted proxy on --email you@example.org --http-port 4480 --https-port 4443
   npx home-hosted proxy add y3p --host sync.example.org --server y3p
   ```

   On your router, forward port 80 to 4480 and port 443 to 4443 of this computer. **Do not add `--sign-in` to this route:** the apps cannot sign in there, and the server checks each device itself.
4. Make an invite with `~/y3p/y3p-server invite --data ~/y3p/data`, and [connect your first device](#connect-your-first-device).

`npx home-hosted service install` starts it with the computer. To update, [make a backup](#back-up), run `npx home-hosted stop y3p`, put the new program in place of the old one, and start it again. This proxy does not limit one client either: see [Limits](#limits).

## With Docker Compose

You need Docker with Compose. Caddy gets the certificate by itself, and the server runs without root.

**1. Make a folder with a file `compose.yaml`:**

```yaml
name: y3p

services:
  y3p:
    image: ghcr.io/namesmt/y3p-server
    command: [serve, --listen, '0.0.0.0:8420', --proxy, 172.30.84.0/24]
    volumes: ['data:/data']
    networks: [inside]
    read_only: true
    security_opt: ['no-new-privileges:true']
    restart: unless-stopped

  caddy:
    image: caddy:2-alpine
    ports: ['80:80', '443:443']
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - caddy:/data
    networks: [inside]
    restart: unless-stopped

networks:
  inside:
    ipam:
      config: [{subnet: 172.30.84.0/24}]

volumes:
  data:
  caddy:
```

**2. Beside it, make a file `Caddyfile`.** Put your own name in place of `sync.example.org`:

```caddyfile
{
	servers {
		timeouts {
			read_header 10s
			read_body 2m
			write 3m
			idle 1m
		}
	}
}

sync.example.org {
	request_body {
		max_size 5MiB
	}
	reverse_proxy y3p:8420
}
```

**3. Start both, and make an invite.** In that folder:

```sh
docker compose up -d
docker compose exec y3p /y3p-server invite
```

Then [connect your first device](#connect-your-first-device).

> [!WARNING]
> - **Never open port 8420 to a network.** The server speaks only HTTP, so others could read tokens on the way. With these files, only Caddy can reach it.
> - **These files do not limit the connections and requests of one client.** Somebody can stop sync for everybody that way, but cannot read or delete anything by it. [Limits](#limits) says how to add more.

## Direct binary

Each [release](https://github.com/NamesMT/y3p/releases) has the program for Linux. Or make it from the source with `cargo build --release --locked -p y3p-server`.

1. Make a user of its own for the server.
2. As that user, start `y3p-server serve --data <folder> --proxy 127.0.0.1`. It listens on `127.0.0.1:8420`, for a proxy on the same computer.
3. Set up [a proxy](#the-proxy) with HTTPS. Without a name, leave out this step and `--proxy 127.0.0.1`.
4. Make an invite with `y3p-server invite --data <folder>`, and [connect your first device](#connect-your-first-device).

The server makes a missing folder itself. One that exists must be for this user only (`chmod 700`), or the server refuses it.

## Connect your first device

The invite is a code for one new person. It works once, and for 7 days. Send it in a way that nobody else can read.

On the device [with your vault](https://y3p.app/guide/start), open **Settings → Sync → Set up sync**. Choose **A y3p server** and press **Continue**. Type the address, such as `https://sync.example.org`, and the invite, then press **Connect**. If Chrome or Firefox asks, allow the address. It worked when you see **Connected**.

Then [add your other devices](https://y3p.app/guide/sync#another-device) in the app. They need no invite.

## What it can see

It never gets a master password, a kit code or a key. The entries are encrypted, also their number and names.

### Files and connections

Whoever runs the server, or gets into its computer, can still see:

- how many people, vaults and devices there are, when each was added, which device added which, and when each last asked
- the size of each file, in steps of 32 KiB, and when it was stored
- the network addresses of the devices, as the proxy does too. The server writes none of them down
- the start of each file, which is not encrypted ([`spec/format.md`](https://github.com/NamesMT/y3p/blob/main/spec/format.md), sections 3 and 4):
  - the version of the format, the random ids of the vault and the device, and a number that goes up with each save on that device
  - whether the vault has a normal recovery kit, whose code opens it alone
  - how much work its password hash takes
  - which device last changed the password or the kit, and about when
  - random values, the encrypted key of the vault, and values with which a device checks a password or kit code

To guess a password with these values, one also needs the secret key. It is only on the devices, in a strict kit and in pairing codes.

Whoever runs the server can also delete files, give out old ones, or let another device have the encrypted files. Devices notice what does not fit, and each has the whole vault.

### Tokens and codes

While a request takes, the server has its token or code in memory as it is, and the file. The proxy sees them too. The database has only the SHA-256 of tokens and codes.

**With a token, somebody can do on the server whatever that device can:** read the encrypted files, end the access of others, and delete the vault there.

### Logs

The log has the time in UTC, kind, status and duration of each request. It never has an id, address, token or code. `waited` is no slow request: a device asks to be told about the next change, and gets an answer after 25 seconds if there was none.

To see which device asks, add `--log-ids` to `serve`. Then each line also has the first 4 characters of the ids of the vault and the device. The app shows those of the devices in **Settings → Sync → Devices**, and `people` those of all vaults. The server does not know the names. Such a log says when each device was used, so take care whom you show it.

## The web app

From a web page, only the app at `https://web.y3p.app` can use the server, if you change nothing. It still needs an invite, a device code or a token.

Chrome and Firefox extensions need no entry in this list. To change which web apps can connect, add `--origins` to `serve`:

| Option | Web apps that can use the server |
|---|---|
| `--origins none` | None |
| `--origins https://vault.example.org` | Only your own |
| `--origins https://web.y3p.app,https://vault.example.org:8443` | Both |

With Docker, change the line `command` in `compose.yaml`, then run `docker compose up -d`:

```yaml
command: [serve, --listen, '0.0.0.0:8420', --proxy, 172.30.84.0/24, --origins, 'https://web.y3p.app,https://vault.example.org:8443']
```

Write each origin exactly as the browser sends it: with the scheme and any nonstandard port, without a path, trailing slash, spaces or wildcards. For a server on your own network, Chrome may ask you to [allow the web app to use the local network](https://developer.chrome.com/blog/local-network-access).

The extension and the commands work with every setting. A program outside the browser can omit `Origin`, so this setting cannot keep such a program out.

## The proxy

The Caddy of [Docker Compose](#with-docker-compose) needs nothing from here, except for [more limits](#limits). For another proxy:

- **It must speak HTTPS** and pass requests on to port 8420, which no network may reach.
- Pass `OPTIONS` through without a login.
- Keep `Origin` on requests, and the server's CORS headers and `Vary` on answers, including errors. Do not add a second set of CORS headers.
- It must replace an `X-Forwarded-For` that a client sends, or add the real address at its end. Caddy replaces it.

### Trusted addresses

Behind a proxy, all requests come from one address. With `--proxy <address or network>`, the server believes what that address says in `X-Forwarded-For`, and limits each client by it. Without `--proxy`, all clients share the limits of one address.

**Name only your proxy, or a network in which nobody else is,** as in `compose.yaml`. A client that is trusted here can pretend to be anybody, and try codes without a limit.

### Limits

**The server limits by itself**, also behind a proxy:

- for each network address: the tries of codes, wrong tokens, and concurrent lookups of codes and unknown tokens
- for each token: the requests
- for each token and person: the files on their way, and the requests that wait
- for each request: 10 seconds for its headers, 30 without progress and 2 minutes in all

`limit` shows the numbers.

**The proxy should limit the rest.** The server cannot tell the connections of one client behind the proxy from those of another.

| What | Good value | Caddy, as with Docker Compose |
|---|---|---|
| Body of a request | 5 MiB. **Not less than 4 MiB**, or large vaults cannot be saved: nginx allows only 1 MiB if nothing is said, and answers 413 with a page that is not from this server | yes |
| Time for the headers | 10 seconds | yes |
| Time for the body | 2 minutes | yes |
| Time until the server answers | at least 60 seconds: a device waits 25 seconds for a change | no limit of its own |
| Connections of one client | 64 | **no** |
| Requests of one client | 10 a second, and some more for a moment | **no** |

**That Caddy does not limit how many connections one client has, or how many requests it sends without a token.** One client can take all 512 connections of the server, and then sync stops for everybody until it ends. Nothing is lost or readable by that. To add more:

- Caddy can limit requests with an additional module, such as [caddy-ratelimit](https://github.com/mholt/caddy-ratelimit), for which you build Caddy yourself.
- The firewall of the computer can limit the connections of each address to port 443.
- nginx instead of Caddy can do all of it.

### nginx

For a server on the same computer that was started with `--proxy 127.0.0.1`:

```nginx
# Count IPv4 addresses separately and IPv6 by /64. A byte can also be a newline.
map $binary_remote_addr $y3p_client {
    "~(?s)^(.{8}).{8}$" $1;
    default $binary_remote_addr;
}
limit_conn_zone $y3p_client zone=y3p_connections:1m;
limit_req_zone $y3p_client zone=y3p_requests:1m rate=10r/s;

server {
    # listen, server_name and the certificate
    client_max_body_size 5m;
    client_header_timeout 10s;
    client_body_timeout 30s;
    limit_conn y3p_connections 64;
    limit_conn_status 429;
    limit_req zone=y3p_requests burst=60 nodelay;
    limit_req_status 429;
    # The addresses of requests have the ids of vaults.
    access_log off;

    location / {
        proxy_pass http://127.0.0.1:8420;
        proxy_set_header X-Forwarded-For $remote_addr;
        proxy_read_timeout 60s;
    }
}
```

## Commands

All are `docker compose exec y3p /y3p-server <command>`, while the server runs. Without Docker: `y3p-server <command> --data <folder>`, as the user of the server. `--help` shows them all, also those of [Back up](#back-up) and [Restore](#restore), and `--version` prints the version.

**Give a code only to somebody whom you know well enough to be sure who asks.** With a code for their vault, a stranger can get the encrypted files, and delete them.

| Command | |
|---|---|
| `invite` | Makes a code for a new person. It works once, for 7 days |
| `people` | Shows everybody with their vaults and devices, and the ids for the commands below |
| `device-code <vault>` | Makes a code for one more device of a vault, for somebody who has only the recovery kit. It works once, for 10 minutes, and ends the last one that was not used |
| `device-code <vault> --end-all` | The same, but first the access of **all** devices ends. Against a thief who removed the others. Every device then needs a code |
| `count-together <vault>` | A vault that a removed device made has limits of its own, so that a thief cannot use up those of the person. If it is a good one, this lets it count with the others again |
| `remove-vault <vault>`, `remove-person <number>` | **Deletes all of it**, on the server only: devices keep their vault. It asks first. What is saved until you answer is deleted too. If the person makes another vault in that time, nothing is deleted |
| `limit` | Shows all limits. `limit space 512` gives each person 512 MiB, after `docker compose restart y3p` |

## If it is down

No entries are lost by that. Each device has the whole vault, keeps what you change, and syncs it when the server is back.

In the folder with `compose.yaml`, see what runs and what the log says:

```sh
docker compose ps -a
docker compose logs --tail 50 y3p caddy
```

If something is stopped, `docker compose up -d` starts it again. **Never use `docker compose down -v`:** it deletes the database.

| What you see | What to do |
|---|---|
| `y3p` runs, but no device can connect | Open `https://sync.example.org/v1/info`, with your name, in a browser on another device. If it shows `"name":"y3p"`, the way to the server works. If not, look at the lines of `caddy`: the name must lead to this computer, and ports 80 and 443 must be open |
| `the database is from another version of y3p-server` | Go back to [the version from before](#update) |
| `… is no database, or a restore was cut off` | Run the same [restore](#restore) again. If there was none, restore a backup |
| `the database is gone, but … is there` | [Restore](#restore) a backup |
| `others can use the folder …` | `chmod 700` for that folder |
| `the database failed: DiskFull …` | Make room on the disk |
| The app says **The server refuses this device** | The server works, but the access of this device has ended. See [Connect a device again](#connect-a-device-again) |

## Back up

In the folder with `compose.yaml`:

```sh
docker compose exec y3p /y3p-server backup /data/backup.sqlite
docker compose cp y3p:/data/backup.sqlite "backup-$(date +%F).sqlite"
```

The first command writes one whole, checked file while the server runs. The second one copies it to your folder. Keep a copy on another computer.

The first command never writes over another file. So before the next backup, take another name, or delete the file that you have copied:

```sh
docker run --rm -v y3p_data:/data caddy:2-alpine rm /data/backup.sqlite
```

Without Docker, run `y3p-server backup <file> --data <folder>` as the user of the server.

**Do not copy `y3p.sqlite` itself:** the newest changes can be in a file beside it.

Keep a backup as safe as the server: it has everything that the server knows. **It is no backup of your vault for you.** For that, everybody needs the [encrypted backup of the app and the recovery kit](https://y3p.app/guide/backup).

## Restore

> [!WARNING]
> This replaces everything on the server by the backup. **On a new computer, or if the old database cannot be read, the access of all devices ends**, because nobody can know which one had ended before.

On a new computer, first make the two files of [Docker Compose](#with-docker-compose), and let the name of the server lead there. Put the backup into the folder with `compose.yaml`. Then, in that folder and with the name of your backup:

```sh
docker compose stop y3p
docker compose run --rm --user 0 -v "$PWD:/backup:ro" y3p restore /backup/backup-2027-01-31.sqlite
docker compose up -d
```

The second command checks the backup, says what will change, and asks before it replaces a database. `--user 0` is there because the backup belongs to you and not to the user of the server.

| | After the restore |
|---|---|
| Access that ended since the backup | Stays ended |
| Devices that were added since | Have no access |
| Codes and invites that were not used | Have ended |
| Vaults that were deleted since | Are there again, without access for anybody |
| Vaults that were made since | Are gone from the server. Their devices keep them. There, press **Settings → Sync → Stop syncing**, choose **Only on this device**, and set up sync again with a new invite |
| The database from before | Stays beside the new one as `y3p.sqlite.before-<time>`, until you delete it. If only a part of it was left, such as `y3p.sqlite-wal`, that stays too, under such a name |

**If it was cut off, run it again.** The server refuses to start where that is needed. A file `y3p.sqlite.new-<text>` that is left over can be deleted.

Without Docker, stop the server, run `y3p-server restore <file> --data <folder>` as its user, and start it again.

### Connect a device again

A device whose access has ended still has its vault, but needs a new code. Its owner needs the newest recovery kit, and with a strict kit also the master password. **After a restore, these are the ones from the time of the backup.**

1. On the device, save or discard any drafts first. Neither backups nor **Compare** include them. Then [export an encrypted backup](https://y3p.app/guide/backup#export).
2. In **Settings → Manage vaults**, remove the vault. It moves to **Removed vaults** and stays there, encrypted. Before that, the app cannot join it again.
3. On the server, find the id of the vault with `people`, and make a code with `device-code <vault>`.
4. In **Settings → Manage vaults**, or on the first page, press **Join a synced vault**. Choose **With the recovery kit**, then **On a y3p server**. Type the address, the **Device code** and then the **Kit code**, and press **Join**. All of this must be done within 10 minutes, so have the kit ready.
5. In **Settings → Manage vaults → Removed vaults**, press **Compare** and bring back what is missing. Keep the removed copy until you’ve compared everything. After a restore, the server does not have what was changed since the backup.

If another device of the vault still has access, a pairing code from **Settings → Sync → Add a device** there can replace steps 3 and 4. It needs the master password, not the kit.

## Update

[Make a backup](#back-up). Then, in the folder with `compose.yaml`, note the version that you have, and get the new one:

```sh
docker compose exec y3p /y3p-server --version
docker compose pull
docker compose up -d
```

A database of another version is refused and left as it is. To go back, write the version that you had into `compose.yaml`, as in `image: ghcr.io/namesmt/y3p-server:<version>`, and run `docker compose up -d`. Take it out again when you want to update.

## Licences

The image has the notices of everything in it as `/licenses.txt`. Whoever passes the image on passes these on too. `node scripts/licenses.mjs y3p-server` writes them for a program that you built without Docker.
