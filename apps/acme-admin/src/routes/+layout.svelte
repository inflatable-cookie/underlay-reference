<script lang="ts">
	import { SessionRefreshNotice } from '@acme/ui/components';
	import { auth } from '#lib/stores/auth.js';
	import { page } from '$app/state';
	import favicon from '#lib/assets/favicon.svg';
	import { resolveAdminPageTitle } from '#lib/utils/page-title.js';
	import { IconProvider } from "@inflatable-cookie/poodle-svelte";
	import { icons } from "#lib/icons.generated.js";
	import "@inflatable-cookie/poodle-core/tokens/styles.css";
	import "@inflatable-cookie/poodle-core/tokens/theme-eclipse.css";
	import "@inflatable-cookie/poodle-core/tokens/density-compact.css";
	import "@inflatable-cookie/poodle-core/tokens/control-size-md.css";
	import "@inflatable-cookie/underlay/styles/base.css";
	// Import Underlay CSS FIRST so our :root overrides take precedence.
	import "@inflatable-cookie/underlay/styles/tokens.css";
	import "@inflatable-cookie/underlay/styles/forms.css";

	let { children } = $props();
</script>

<svelte:head>
	<title>{resolveAdminPageTitle(page.route.id, page.url.pathname)}</title>
	<link rel="icon" href={favicon} />
</svelte:head>

<IconProvider {icons}>
<div
	class="admin-theme-shell"
	data-theme="eclipse"
	data-density="compact"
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
</IconProvider>

<style>
	:global(.admin-theme-shell) {
		/* Core colors */
		--admin-color-bg: var(--poodle-color-background-canvas);
		--admin-color-surface: var(--poodle-color-background-panel);
		--admin-color-surface-subtle: var(--poodle-color-background-surface);
		--admin-color-surface-card: var(--poodle-color-background-surface);
		--admin-color-border-subtle: var(--poodle-color-border-subtle);
		--admin-color-border-strong: var(--poodle-color-border-default);
		--admin-color-text: var(--poodle-color-text-primary);
		--admin-color-text-muted: var(--poodle-color-text-secondary);
		--admin-color-accent: var(--poodle-color-accent-base);
		/* Status colors */
		--admin-color-success: var(--poodle-color-status-success);
		--admin-color-success-subtle: color-mix(in srgb, var(--poodle-color-status-success) 18%, transparent);
		--admin-color-warning: var(--poodle-color-status-warning);
		--admin-color-warning-subtle: color-mix(in srgb, var(--poodle-color-status-warning) 18%, transparent);
		--admin-color-danger: var(--poodle-color-status-danger);
		--admin-color-danger-subtle: color-mix(in srgb, var(--poodle-color-status-danger) 18%, transparent);
		--admin-color-danger-text: var(--poodle-color-status-danger);
		--admin-color-info: var(--poodle-color-accent-base);
		--admin-color-info-subtle: color-mix(in srgb, var(--admin-color-info) 18%, transparent);

		--color-text-muted: var(--admin-color-text-muted);
	}

	:global(.admin-theme-shell) {
		min-height: 100vh;
		--poodle-surface: var(--poodle-color-background-canvas);
	}

	:global(html) {
		font-size: 112.5%;
	}

	:global(body) {
		margin: 0;
		padding: 0;
		min-height: 100vh;
		background: var(--poodle-color-background-canvas);
		color: var(--poodle-color-text-primary);
		font-family: var(--poodle-typography-font-family-sans);
		--poodle-surface: var(--poodle-color-background-canvas);
	}
</style>
