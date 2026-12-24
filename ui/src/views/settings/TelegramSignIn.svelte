<script lang="ts">
  import { renderSVG } from 'uqr';
  import { call, openOutside, reason } from '../../lib/api';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';

  interface Props {
    ondone: () => Promise<void> | void;
    onback: () => void;
    problem: string | null;
    finishing: boolean;
  }
  let { ondone, onback, problem, finishing }: Props = $props();

  type Signed = { name?: string; password?: boolean; hint?: string | null } | null;

  let step = $state<'app' | 'scan' | 'phone' | 'code' | 'password'>('app');
  let apiId = $state('');
  let apiHash = $state('');
  let phone = $state('');
  let code = $state('');
  let password = $state('');
  let hint = $state<string | null>(null);
  let qr = $state('');
  let busy = $state(false);
  let wrong = $state<string | null>(null);

  async function run(work: () => Promise<void>) {
    busy = true;
    wrong = null;
    try {
      await work();
    } catch (e) {
      wrong = reason(e);
    }
    busy = false;
  }

  async function take(answer: Signed) {
    if (answer?.password) {
      hint = answer.hint ?? null;
      step = 'password';
    } else if (answer?.name) {
      await ondone();
    }
  }

  const start = () =>
    run(async () => {
      await call('telegram.start', { apiId: Number(apiId.trim()), apiHash });
      step = 'scan';
    });

  // The code on screen is good for half a minute, then a new one is needed.
  $effect(() => {
    if (step !== 'scan') return;
    let stopped = false;
    let expires = 0;
    const loop = async () => {
      while (!stopped) {
        try {
          if (Date.now() / 1000 > expires - 3) {
            const next = await call<{ url: string; expires: number }>('telegram.qr');
            expires = next.expires;
            qr = renderSVG(next.url, { border: 2 });
          }
          const answer = await call<Signed>('telegram.poll');
          if (stopped) return;
          if (answer) return void (await take(answer));
        } catch (e) {
          wrong = reason(e);
          return;
        }
        await new Promise((r) => setTimeout(r, 1500));
      }
    };
    void loop();
    return () => (stopped = true);
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (step === 'app') void start();
    else if (step === 'phone') void run(async () => (await call('telegram.phone', { phone }), void (step = 'code')));
    else if (step === 'code') void run(async () => take(await call<Signed>('telegram.code', { code })));
    else if (step === 'password') void run(async () => take(await call<Signed>('telegram.password', { password })));
  }
</script>

<form onsubmit={submit}>
  {#if step === 'app'}
    <p class="prose">
      HuangNotes signs in to your own account and keeps your library in a private channel that only you can see. Telegram wants to know
      which program is asking. Open my.telegram.org, sign in, choose API development tools, create an app with any name, and copy two
      values here.
    </p>
    <div class="buttons"><Button icon="arrow-square-out" onclick={() => openOutside('https://my.telegram.org')}>Open my.telegram.org</Button></div>
    <Field label="App api_id"><input bind:value={apiId} inputmode="numeric" pattern="\s*[0-9]+\s*" required autocomplete="off" /></Field>
    <Field label="App api_hash"><input bind:value={apiHash} required autocomplete="off" spellcheck="false" /></Field>
    <p class="prose">
      Telegram watches accounts that sign in through programs other than its own and can limit or close one. Your notes stay on every
      device either way, but don't let Telegram hold your only backup.
    </p>
  {:else if step === 'scan'}
    <p class="prose">On your phone open Telegram, then Settings, Devices, Link Desktop Device, and point the camera here.</p>
    <!-- Drawn on this device from the address Telegram gave. -->
    <div class="qr" aria-label="Code to scan with Telegram" role="img">{@html qr}</div>
    <button type="button" class="link" onclick={() => (step = 'phone')}>Sign in with a phone number instead</button>
  {:else if step === 'phone'}
    <Field label="Phone number" help="With the country code, for example +84 …">
      <input type="tel" bind:value={phone} required autocomplete="tel" />
    </Field>
    <button type="button" class="link" onclick={() => (step = 'scan')}>Scan a code instead</button>
  {:else if step === 'code'}
    <Field label="Code" help="Telegram has sent it to your other devices, or by SMS.">
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={code} inputmode="numeric" autocomplete="one-time-code" required autofocus />
    </Field>
  {:else}
    <Field label="Your two-step verification password" help={hint ? `Your hint: ${hint}` : undefined}>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="password" bind:value={password} required autofocus autocomplete="off" />
    </Field>
  {/if}

  {#if wrong ?? problem}<p class="problem" role="alert">{wrong ?? problem}</p>{/if}
  <div class="buttons">
    <Button onclick={onback}>Back</Button>
    {#if finishing}
      <Button busy>Looking for your library</Button>
    {:else if step !== 'scan'}
      <Button kind="solid" type="submit" {busy}>{step === 'phone' ? 'Send me a code' : 'Next'}</Button>
    {:else if wrong}
      <Button kind="solid" onclick={() => ((wrong = null), (step = 'app'))}>Start again</Button>
    {/if}
  </div>
</form>

<style>
  form {
    display: grid;
    gap: 16px;
  }
  .qr {
    width: 232px;
    height: 232px;
    /* Cameras expect dark on light in either theme. */
    background: white;
    border: 1px solid var(--line);
    border-radius: var(--r-2);
    overflow: hidden;
  }
  .qr :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
  .link {
    justify-self: start;
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 0.18em;
  }
  .problem {
    max-width: 60ch;
    color: var(--bad);
  }
</style>
