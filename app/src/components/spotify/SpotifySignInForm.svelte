<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { spotifyEnterCode, spotifySignIn } from "../../lib/api";
  import { spotify } from "../../lib/spotify.svelte";

  // Spotify signs in with a code it emails, so Melo never sees a password.
  let email = $state("");
  let code = $state("");
  /** How long the emailed code is, once Spotify has sent one. */
  let codeLength = $state<number | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function step(what: string, run: () => Promise<void>) {
    busy = true;
    error = null;
    try {
      await run();
    } catch (e) {
      error = t("Could not {what}: {error}", { what: t(what), error: String(e) });
    } finally {
      busy = false;
    }
  }

  const sendCode = (e: SubmitEvent) => {
    e.preventDefault();
    if (!email.trim()) return;
    void step("send the code", async () => {
      const next = await spotifySignIn(email.trim());
      if (next.step === "needs_code") {
        codeLength = next.length;
        code = "";
      } else {
        await spotify.refreshSession();
      }
    });
  };

  const enterCode = (e: SubmitEvent) => {
    e.preventDefault();
    if (!code.trim()) return;
    void step("sign in", async () => {
      const next = await spotifyEnterCode(code.trim());
      if (next.step === "needs_code") {
        error = t("That code didn't work. Check the newest email from Spotify and try again.");
        code = "";
      } else {
        codeLength = null;
        email = "";
        await spotify.refreshSession();
      }
    });
  };

  function startOver() {
    codeLength = null;
    code = "";
    error = null;
  }
</script>

{#if codeLength == null}
  <form class="sign-in" onsubmit={sendCode}>
    <input
      type="email"
      bind:value={email}
      placeholder={t("Your Spotify email")}
      aria-label={t("Your Spotify email")}
      autocomplete="email"
      spellcheck="false"
      disabled={busy}
    />
    <button class="primary" type="submit" disabled={busy || !email.trim()}>{t("Send code")}</button>
  </form>
{:else}
  <form class="sign-in" onsubmit={enterCode}>
    <input
      type="text"
      bind:value={code}
      placeholder={t("{count}-digit code", { count: codeLength })}
      aria-label={t("The code Spotify emailed you")}
      autocomplete="one-time-code"
      inputmode="numeric"
      maxlength={codeLength || undefined}
      spellcheck="false"
      disabled={busy}
    />
    <button class="primary" type="submit" disabled={busy || !code.trim()}>{t("Sign in")}</button>
    <button class="secondary" type="button" disabled={busy} onclick={startOver}>{t("Back")}</button>
  </form>
  <p class="hint">{t("Spotify emailed a code to {email}. It can take a minute to arrive.", { email: email.trim() })}</p>
{/if}
{#if error}<p class="error-box" role="alert">{error}</p>{/if}

<style>
  .sign-in {
    display: flex;
    gap: var(--space-2);
    flex-wrap: wrap;
    justify-content: center;
  }

  input {
    flex: 1;
    min-width: 200px;
    height: 36px;
    padding: 0 var(--space-4);
    border-radius: var(--radius-pill);
    color: var(--text-primary);
    font: inherit;
  }

  .hint {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }
</style>
