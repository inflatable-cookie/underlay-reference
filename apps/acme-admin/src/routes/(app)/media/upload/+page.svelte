<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { useToasts } from "@inflatable-cookie/underlay/runtime/feedback";
  import { MediaUploadWorkflowPage } from "@inflatable-cookie/underlay/templates";
  import {
    MAX_FILE_SIZE,
    checkDuplicate,
    createAndUpload,
    replaceUpload
  } from "#lib/utils/upload-pipeline.js";

  const toastStore = useToasts();
  const replaceMediaId = $derived(page.url.searchParams.get("replace"));

  function notify(variant: "success" | "info" | "error", message: string): void {
    toastStore.push({ variant, message });
  }
</script>

<MediaUploadWorkflowPage
  {replaceMediaId}
  maxFileSize={MAX_FILE_SIZE}
  checkDuplicate={(file) => checkDuplicate(file, fetch)}
  createUpload={({ file, title, onProgress }) =>
    createAndUpload({
      file,
      fetchFn: fetch,
      title,
      onProgress
    })}
  replaceUpload={({ file, mediaId, onProgress }) =>
    replaceUpload({
      file,
      mediaId,
      fetchFn: fetch,
      onProgress
    })}
  navigate={(href) => goto(href)}
  onToast={notify}
/>
