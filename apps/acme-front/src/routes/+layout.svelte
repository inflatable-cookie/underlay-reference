<script lang="ts">
	import { SessionRefreshNotice } from '@acme/ui/components';
	import { auth } from '#lib/stores/auth.js';
	import favicon from '#lib/assets/favicon.svg';
	import "@inflatable-cookie/poodle-core/tokens/styles.css";
	import "@inflatable-cookie/poodle-core/tokens/theme-iceberg.css";
	import "@inflatable-cookie/poodle-core/tokens/density-comfortable.css";
	import "@inflatable-cookie/poodle-core/tokens/control-size-md.css";
	import "@inflatable-cookie/underlay/styles/base.css";
	import "@inflatable-cookie/underlay/styles/tokens.css";
	import "@inflatable-cookie/underlay/styles/forms.css";

	let { children } = $props();
</script>

<svelte:head>
	<title>Acme Tasks</title>
	<link rel="icon" href={favicon} />
</svelte:head>

<div
	class="container front-theme-shell"
	data-theme="iceberg"
	data-density="comfortable"
	data-control-size="md"
>
	{#if $auth.refreshRateLimited}
		<SessionRefreshNotice onRetry={auth.retrySession} />
	{:else if $auth.refreshFailed && !$auth.user}
		<SessionRefreshNotice
			message="Could not restore your session due to a temporary error. Please try again."
			onRetry={auth.retrySession}
		/>
	{/if}
	{#if (!$auth.refreshRateLimited && !$auth.refreshFailed) || $auth.user}
		{@render children()}
	{/if}
</div>

<style>
	:global(body) {
		margin: 0;
		font-family: var(--poodle-typography-font-family-sans);
		background: var(--poodle-color-background-canvas);
		color: var(--poodle-color-text-primary);
		--poodle-surface: var(--poodle-color-background-canvas);
	}

	.container {
		max-width: 980px;
		margin: 0 auto;
		padding: 1.25rem;
	}

	:global(.front-theme-shell) {
		min-height: 100vh;
	}
</style>
