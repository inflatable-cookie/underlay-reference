<script lang="ts">
  import type { QueryParams } from "@inflatable-cookie/underlay/client/query";
  import {
    SystemScheduledTasksListPage,
    toPagedListResult
  } from "@inflatable-cookie/underlay/templates";
  import { adminCommands, type ScheduledTaskSummary } from "@api-client";

  interface Props {
    title?: string;
    backHref?: string;
    backLabel?: string;
    query: QueryParams;
    onQueryChange: (query: QueryParams) => void;
  }

  let {
    title = "Scheduled Tasks",
    backHref = "/system",
    backLabel = "Back to system",
    query,
    onQueryChange
  }: Props = $props();
</script>

<SystemScheduledTasksListPage
  {title}
  {backHref}
  {backLabel}
  {query}
  {onQueryChange}
  dataLoader={async (fetch, _token, request) => {
    const response = await adminCommands.listScheduledTasks(fetch, {
      enabled: request.enabled,
      page: request.page,
      limit: request.limit
    });
    return toPagedListResult<ScheduledTaskSummary>(response);
  }}
  triggerAction={async (task, fetch) => {
    const result = await adminCommands.triggerScheduledTask(task.id, fetch);
    return { jobId: result.jobId };
  }}
  toggleAction={async (task, fetch) => {
    await adminCommands.toggleScheduledTask(task.id, !task.enabled, fetch);
  }}
/>
