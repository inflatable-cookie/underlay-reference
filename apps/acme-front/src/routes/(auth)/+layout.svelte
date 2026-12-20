<script lang="ts">
  let { children } = $props();
</script>

<div class="auth-layout">
  <div class="auth-card">
    {@render children()}
  </div>
</div>

<style>
  .auth-layout {
    min-height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 1rem;
  }

  .auth-card {
    width: 100%;
    max-width: 24rem;
    background: var(--poodle-color-background-elevated);
    border: 1px solid var(--poodle-color-border-default);
    border-radius: 0.5rem;
    padding: 2rem;
    box-shadow: 0 4px 6px -1px rgba(0, 0, 0, 0.1);
  }
</style>
