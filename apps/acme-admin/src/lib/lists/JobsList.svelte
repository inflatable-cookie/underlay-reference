<script lang="ts">
  import type { QueryParams } from "@inflatable-cookie/underlay/client/query";
  import { SystemJobListPage, toPagedListResult } from "@inflatable-cookie/underlay/templates";
  import type { SystemJobListRequest } from "@inflatable-cookie/underlay/templates";
  import {
    adminCommands,
    type JobStatus,
    type JobSummary
  } from "@api-client";

  interface Props {
    title?: string;
    backHref?: string;
    backLabel?: string;
    query: QueryParams;
    onQueryChange: (query: QueryParams) => void;
  }

  let {
    title = "Job Queue",
    backHref = "/system",
    backLabel = "Back to system",
    query,
    onQueryChange
  }: Props = $props();

  function getStatus(status: SystemJobListRequest["status"]): JobStatus | undefined {
    return typeof status === "string" ? status as JobStatus : undefined;
  }
</script>

<SystemJobListPage
  {title}
  {backHref}
  {backLabel}
  {query}
  {onQueryChange}
  dataLoader={async (fetch, _token, request) => {
    const response = await adminCommands.listJobs(fetch, {
      status: getStatus(request.status),
      page: request.page,
      limit: request.limit
    });
    return toPagedListResult<JobSummary>(response);
  }}
  statsLoader={async (fetch) => await adminCommands.getJobStats(fetch)}
  retryAction={async (job, fetch) => {
    await adminCommands.retryJob(job.id, fetch);
  }}
  cancelAction={async (job, fetch) => {
    await adminCommands.cancelJob(job.id, fetch);
  }}
/>
