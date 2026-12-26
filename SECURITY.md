# Security

## Reporting a problem

Please do not open a public issue for a security problem. Use GitHub's private report instead: on the repository page, open the **Security** tab and choose **Report a vulnerability**. Say what you found, what you did to find it, and which release you run.

zugpanel is a small project kept by one person. I will answer within a week or so, and tell you when it is fixed. A fix comes as a new release.

Only the newest release gets fixes.

## Give it as little access as you can

zugpanel only needs to read, and to flip the odd switch. Give it exactly that and nothing more, for every source. Then a leaked token or password, or a mistake in a query, can do only a little harm.

**Always make a user of its own for zugpanel, in each system.** Never reuse your own account, an admin account, or the password you use for anything else. A user of its own can be taken away, or have its token changed, without touching anything else.

**PostgreSQL.** Make a role that can log in, can only read, and only what the tiles show:

```
CREATE ROLE zugpanel_reader LOGIN PASSWORD '...';
GRANT CONNECT ON DATABASE mydb TO zugpanel_reader;
GRANT USAGE ON SCHEMA public TO zugpanel_reader;
GRANT SELECT ON the_table, another_table TO zugpanel_reader;
```

Name the tables the tiles read. Do not grant `SELECT ON ALL TABLES` when a few tables are enough, and never give it the right to write. In `pg_hba.conf` let that role in from the network of your Pis only, with `scram-sha-256`.

**Home Assistant.** Make a user for the panel, in Home Assistant, and make the long-lived token in that user's profile. Do not make it an administrator: a user that is not cannot change settings or add users. Know the limit, though: a token can do what its user can do, and Home Assistant has no setting that limits a token to some devices. A panel that has switches or a thermostat can switch anything its user can reach, so do not hand a token like that to anyone you do not trust with those devices. A panel that only shows values never sends a command. Take away a token that is not in use any more, on the same profile page.

**Prometheus.** It has no logins of its own, so what protects it is the network: let only the Pis query it, with a firewall or the proxy in front of it. zugpanel only sends queries, and never writes.

**The Pi.** The panel runs as its own user, `zugpanel`, that cannot log in. Keep your own account for logging in, and do not run the panel as root or as your own user.

**Think about what a tile shows.** A screen on a wall can be read by anyone who passes it. Show on it what you are happy for everybody in that room to see.

## What to know when you run it

**Secrets stay out of the config.** Tokens and passwords go in the environment, never in the config file: `HA_TOKEN`, `POSTGRES_PASSWORD` and `NTFY_TOKEN`. On the Pi they are in `/opt/zugpanel/.env.pi`, which only its owner and the `zugpanel` group can read. On your computer, if you use the scripts, they are in `.env.local`, which git ignores. Do not commit either file, and do not paste them into an issue or a log.

**Secrets on the Pi are not encrypted by default.** `.env.pi` is a plain file on the SD card or disk, and Raspberry Pi OS does not encrypt that by default. Anyone who holds the card, or can boot the Pi from another system, can read it. File permissions protect it from other users of a running system, not from that. If that matters to you, turn on disk encryption for the partition that holds `/opt/zugpanel` (a Pi that unlocks itself at boot with the key on the same card gains little, so decide how it unlocks), or keep the Pi where only you can reach it. Whichever you choose, give the panel tokens and passwords that can only do what it needs, and if a card is lost, revoke the Home Assistant token and change the database password. zugpanel does not encrypt anything itself.

**The config is trusted.** It names the servers, the queries and the files to read (`ca_cert`). Treat who may write it as you treat who may log in to the Pi. The folder `/opt/zugpanel` belongs to the `zugpanel` group, and whoever is in that group can change the config and read the secrets, so keep the group small. The install puts only the person who installs in it.

**TLS is on and checked.** Connections to Home Assistant and Prometheus over `https://`, and to PostgreSQL by default, check the certificate and the host name of the server. A server with a certificate of your own authority is trusted by naming that authority's file with `ca_cert`, and then only that authority is trusted. PostgreSQL with `?sslmode=disable` and `http://` URLs send the token, the queries and the answers in the clear, and the PostgreSQL password too unless the server uses `scram-sha-256`: use them on a network you trust, or not at all.

**The metrics page has no password.** With `metrics: listen:` set, the panel serves `/metrics` to anyone who can reach that address. Bind it to an address only your Prometheus can reach, such as the Pi's own LAN address rather than `0.0.0.0` on a network with other people on it, or leave `metrics` out.

**The service does not run as root.** The unit runs as the user `zugpanel`, which is in the `video` and `input` groups for the screen and the touch input, and no others. Know that the `input` group can read every input device on the Pi, a keyboard too, so do not type secrets on a keyboard of a Pi that runs a panel you do not trust. Only two lines, which let go of and take back the console, run as root.

**What is downloaded is checked.** The installer checks every file against `SHA256SUMS` of the same release before it uses it. The checksums come from the same place as the program, so they protect against a broken or changed download, not against someone who can change the release itself. The one line install runs a script from the release: read it first if you want to know what it does, the README shows how.

**No outside calls.** zugpanel talks only to the servers named in your config. It sends nothing to the project and checks for no updates.
