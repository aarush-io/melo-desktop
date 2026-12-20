# Melo update service

A small Cloudflare Worker that hands Melo Desktop's private betas to testers who joined
with a code. It runs on Cloudflare's free Workers plan with a free D1 database, so it
needs no payment card.

## How the pieces fit

```
Stable tag v1.2.3   -> Actions -> draft release on melo-desktop -> Aarush presses Publish
Stable Melo         <- releases/latest/download/latest.json (public, no server)

Beta tag v1.2.3-beta.1 -> Actions -> artifacts -> Aarush approves -> release in melo-builds (private)
Beta Melo           <- this service: checks the device token, sends GitHub's short-lived link
```

- **Codes.** Aarush makes codes with `admin.js` and gives one to each tester in Discord.
  A code works once: the computer that uses it in Settings, About, "Join the private
  beta" gets a device token, kept encrypted in the system keychain. Only a hash of the
  token is stored here.
- **Updates.** A beta copy of Melo asks both GitHub (stable) and this service (beta) and
  installs the newer, so a stable release passes the betas of its version. If the beta
  check fails, because the service is down or the computer was removed, Melo keeps
  getting stable updates.
- **Files.** Betas are releases in the private `melo-builds` repository. The service holds
  a token that can only read it. For a download it checks the device token and redirects
  to GitHub's own link, which works for a few minutes; the file never passes through the
  Worker. Melo sends its token in the `Authorization` header, which isn't passed on to
  that link.
- **First install.** The service's home page asks for a code and lists the newest beta's
  installers. It doesn't use the code up; the tester joins in Melo with the same code.
- **Signing.** Every update package is signed with the update key. Even someone past the
  code check couldn't make Melo install a file Aarush didn't sign.

What the codes control is who gets ready-made builds and automatic updates. Melo's
source is public, so anyone can still build a beta themselves, and a tester can pass an
installer on.

## Endpoints

| Request | Who | What |
|---|---|---|
| `POST /beta/activate` `{"code", "system"}` | Melo | A device token, or 400 not a code, 404 no such code, 409 already used, 403 turned off |
| `GET /beta/latest.json` | Melo, with `Authorization: Bearer <token>` | The newest beta's update file with downloads pointed here; 204 if no beta is out; 401 without a valid token |
| `GET /beta/download/<tag>/<file>` | Melo, with the token | A redirect to GitHub's short-lived link |
| `GET /`, `POST /`, `POST /get` | Testers in a browser | The code page and installer downloads |
| `/admin/...` | `admin.js`, with `ADMIN_TOKEN` | Make, list, note and turn off codes. Answers 404 to anyone else |
| `GET /health` | Anyone | `ok` |

## Setting it up

Everything here is done once, by Aarush, in Aarush's own accounts. Nothing in this
repository holds a secret.

### 1. The private builds repository

1. On GitHub, create a **private** repository `aarush-io/melo-builds`. Tick "Add a
   README file", because a release needs at least one commit to tag.
2. Make two **fine-grained personal access tokens** (Settings, Developer settings,
   Fine-grained tokens), each with "Only select repositories" set to `melo-builds` alone:
   - **melo-builds write**: Repository permissions, Contents: Read and write. It goes in
     melo-desktop's `beta` environment (step 3).
   - **melo-builds read**: Contents: Read-only. It goes in the Worker (step 4).

   Pick the longest expiry GitHub offers and put a reminder in your calendar a week
   before it. When the read token expires, beta updates stop for every tester until a new
   one is set (stable updates keep working).

### 2. The update key

On your own computer, in `app/`:

```sh
npx tauri signer generate -w ~/.tauri/melo-updates.key
```

Give it a password. Then in melo-desktop, Settings, Secrets and variables, Actions:

- secret `TAURI_SIGNING_PRIVATE_KEY`: the contents of `~/.tauri/melo-updates.key`
- secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the password
- variable `MELO_UPDATER_PUBKEY`: the contents of `~/.tauri/melo-updates.key.pub`

Save the key file and its password in your password manager. If the key is lost, no
installed copy of Melo can ever update again; if it leaks, someone could sign a fake
update. Never commit it.

### 3. The beta environment and variables

In melo-desktop, Settings, Environments, create **`beta`**:

- **Required reviewers: yourself.** Without this the publish job runs with no approval.
- Environment secret `MELO_BUILDS_TOKEN`: the **melo-builds write** token.

Then in Settings, Secrets and variables, Actions, Variables:

- `MELO_BUILDS_REPO`: `aarush-io/melo-builds`
- `MELO_BETA_SERVICE`: the Worker's address from step 4, such as
  `https://melo-updates.<your-subdomain>.workers.dev`. Every build after this can join the
  beta. Once a build ships with an address, that address has to keep working.

### 4. The Worker, in the Cloudflare account that runs the Android stats service

In `services/update-service/`, with Node.js 18 or newer:

```sh
npx wrangler login
npx wrangler d1 create melo-updates
```

Put the `database_id` it prints into `wrangler.toml` (it isn't a secret). Then:

```sh
npx wrangler d1 execute melo-updates --remote --file schema.sql
npx wrangler secret put GITHUB_TOKEN     # paste the melo-builds read token
npx wrangler secret put ADMIN_TOKEN      # paste a long random string, e.g. from: openssl rand -base64 32
npx wrangler deploy
```

`deploy` prints the address. Opening `<address>/health` should show `ok`. Keep the admin
token in your password manager.

### 5. Codes

```sh
export MELO_UPDATES_URL=https://melo-updates.<your-subdomain>.workers.dev
export MELO_ADMIN_TOKEN=<the admin token>
node admin.js make 1 --note "sam#1234"   # one code, noted with who it's for
node admin.js make 20                    # a batch to note later
node admin.js note MELO-XXXX-XXXX-XXXX "sam#1234"
node admin.js list                       # every code, its state and when it last looked for a beta
node admin.js list --unused
node admin.js revoke MELO-XXXX-XXXX-XXXX # the code can't join, and its computer stops getting betas
```

A lost or new computer needs a new code.

### 6. The Discord bot (optional)

The Melo Discord bot can hand out codes itself: a panel in `#get-the-beta` with a **Get my
beta code** button, the **Desktop Beta Tester** role, and tester-only chat and bug forum. The
service decides who gets a code:

- One code per Discord account; pressing the button again shows the same code.
- `BETA_LIMIT` testers at once (200, in `wrangler.toml`). A place is taken by every computer
  that joined and every bot code that hasn't expired. Codes made with `admin.js` only take a
  place once used.
- A bot code expires after `CODE_EXPIRY_DAYS` (3) if nobody joins with it, and the place goes
  to the next person on the waitlist.

Once, on a database made before the bot:

```sh
npx wrangler d1 execute melo-updates --remote --file migrations/0001_discord_bot.sql
```

Then set `BETA_BOT_TOKEN` to a long random string, put the same string in the bot's `.env` as
`MELO_BETA_BOT_TOKEN`, deploy, and run `/beta-setup` in Discord. See the bot's README.

### 7. The dashboard

Open `/admin` on the Worker's address and sign in with `ADMIN_TOKEN`. It shows places
taken, codes claimed, downloads, joins, testers active today and this week, joins per day,
the split by system, every tester with their state, and the waitlist, and can turn a code
off. The browser keeps a signed cookie for 7 days, never the token. Downloads are counted
from `migrations/0002_downloads.sql` on, so run that once on the existing database:

```
npx wrangler d1 execute melo-updates --remote --file migrations/0002_downloads.sql
```

## Each beta

1. Merge a pull request that sets the version (`Cargo.toml`, `Cargo.lock`,
   `app/package.json`, `app/package-lock.json`) to the beta, such as `1.0.0-beta.2`, and
   gives `CHANGELOG.md` a `## 1.0.0-beta.2` section; that section becomes the release notes.
2. Tag the merged commit and push the tag:
   `git tag v1.0.0-beta.2 && git push origin v1.0.0-beta.2`.
3. The Release workflow builds every package. Download them from the run's artifacts and
   try them.
4. Approve the "Publish the beta to testers" job. Testers get the beta at their next check
   (at start, then every six hours).
5. After about three days with no serious bug, release stable the same way with a version
   like `1.0.0`: that makes a draft on melo-desktop's Releases page, and nothing is public
   until you press Publish. Nothing moves to stable by itself.

A bad beta is fixed by the next beta. To stop new testers getting it meanwhile, mark the
previous release as latest in melo-builds ("Set as the latest release"); copies that
already installed the bad one keep it until a newer version comes out.

## First test run

Before handing codes out: make a few codes, tag `v1.0.0-beta.1`, install it from the
code page on each system you have, join with a code, then tag `v1.0.0-beta.2` and check
that beta.1 updates itself. Also check that a copy without a code ignores betas, that a
turned-off code stops getting them, and that "Go back to the stable version now" works
once a stable release exists.

## Tests

```sh
npm test
```

The tests run the Worker against Node's built-in SQLite in place of D1 and a stand-in
for GitHub. They need no packages.
