<script lang="ts">
  import { Button } from "@inflatable-cookie/poodle-svelte";

  let {
    onRetry,
    message = "Too many session refresh attempts. Wait up to an hour and try again.",
  }: {
    onRetry: () => Promise<void>;
    message?: string;
  } = $props();
  let retrying = $state(false);

  async function retry() {
    retrying = true;
    try {
      await onRetry();
    } finally {
      retrying = false;
    }
  }
</script>

<div class="notice">
  <p role="status">{message}</p>
  <Button type="button" disabled={retrying} onClick={retry}>Retry session</Button>
</div>

<style>
  .notice {
    position: fixed;
    z-index: 120;
    inset-inline: 1rem;
    inset-block-end: 1rem;
    max-width: 34rem;
    margin-inline: auto;
    padding: 1rem;
    border: 1px solid var(--poodle-color-border-default);
    border-radius: 0.5rem;
    background: var(--poodle-color-background-panel);
    box-shadow: var(--poodle-shadow-lg);
  }

  p {
    margin: 0 0 0.75rem;
  }
</style>
