<script lang="ts">
  import type { Snippet } from "svelte";

  type TaskStatus = "pending" | "in_progress" | "completed" | "cancelled";

  interface Props {
    status: TaskStatus;
    size?: "sm" | "md" | "lg";
    children?: Snippet;
  }

  let { status, size = "md", children }: Props = $props();

  const labels: Record<TaskStatus, string> = {
    pending: "Pending",
    in_progress: "In Progress",
    completed: "Completed",
    cancelled: "Cancelled"
  };

  const label = $derived(labels[status] ?? status);
</script>

<span class="task-status-badge {status} size-{size}">
  <span class="indicator"></span>
  {#if children}
    {@render children()}
  {:else}
    {label}
  {/if}
</span>

<style>
  .task-status-badge {
    display: inline-flex;
    align-items: center;
    gap: var(--underlay-space-1, 0.25rem);
    padding: var(--underlay-space-1, 0.25rem) var(--underlay-space-2, 0.5rem);
    border-radius: var(--underlay-radius-pill, 9999px);
    font-weight: 500;
    white-space: nowrap;
  }

  /* Sizes */
  .size-sm {
    font-size: calc(1em * var(--underlay-font-scale-xxs, 0.75));
    padding: 0.125rem var(--underlay-space-1, 0.25rem);
  }

  .size-md {
    font-size: calc(1em * var(--underlay-font-scale-xs, 0.85));
  }

  .size-lg {
    font-size: calc(1em * var(--underlay-font-scale-sm, 0.9));
    padding: var(--underlay-space-1, 0.25rem) var(--underlay-space-3, 0.75rem);
  }

  .indicator {
    width: 0.5em;
    height: 0.5em;
    border-radius: 50%;
    flex-shrink: 0;
  }

  /* Status variants */
  .pending {
    background: var(--poodle-color-fill-rest);
    color: var(--poodle-color-text-secondary);
  }

  .pending .indicator {
    background: var(--poodle-color-text-secondary);
  }

  .in_progress {
    background: var(--poodle-color-select-accentSubtle);
    color: var(--poodle-color-text-primary);
  }

  .in_progress .indicator {
    background: var(--poodle-color-accent-base);
    animation: pulse 2s ease-in-out infinite;
  }

  .completed {
    background: var(--poodle-color-status-successFill);
    color: var(--poodle-color-status-success);
  }

  .completed .indicator {
    background: var(--poodle-color-status-success);
  }

  .cancelled {
    background: var(--poodle-color-status-dangerFill);
    color: var(--poodle-color-status-danger);
  }

  .cancelled .indicator {
    background: var(--poodle-color-status-danger);
  }

  @keyframes pulse {
    0%, 100% {
      opacity: 1;
    }
    50% {
      opacity: 0.5;
    }
  }
</style>
