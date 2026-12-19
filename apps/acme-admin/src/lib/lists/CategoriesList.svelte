<script lang="ts">
  import { gotoWithContext } from "@inflatable-cookie/underlay/client/navigation";
  import type { QueryParams } from "@inflatable-cookie/underlay/client/query";
  import { useToasts } from "@inflatable-cookie/underlay/runtime/feedback";
  import { EntityListPage, toPagedListResult } from "@inflatable-cookie/underlay/templates";
  import { adminCommands, type CategoryWithCounts } from "@api-client";
  import { CategoryListCard } from "#lib/cards/index.js";

  interface Props {
    title?: string;
    hideTitle?: boolean;
    subtitle?: string;
    eyebrow?: string;
    headerLevel?: 1 | 2 | 3 | 4 | 5 | 6;
    backHref?: string;
    backLabel?: string;
    query: QueryParams;
    onQueryChange: (query: QueryParams) => void;
  }

  let {
    title = "Categories",
    hideTitle = false,
    subtitle,
    eyebrow,
    headerLevel = 2,
    backHref = "/",
    backLabel = "Back to dashboard",
    query,
    onQueryChange
  }: Props = $props();

  const toastStore = useToasts();

  async function dataLoader(fetch: typeof window.fetch, token: string | null, nextQuery: QueryParams) {
    const response = await adminCommands.listCategories(fetch, nextQuery);
    return toPagedListResult(response);
  }

  async function handleDeleteCategory(categoryId: string) {
    await adminCommands.softDeleteCategory(categoryId, fetch);
    toastStore.push({ variant: "success", message: "Category deleted" });
  }

  async function handleBatchDelete(ids: string[]) {
    const result = await adminCommands.batchDeleteCategories({ ids }, fetch);
    toastStore.push({
      variant: "success",
      message: `Deleted ${result.deleted} categor${result.deleted === 1 ? "y" : "ies"}`
    });
  }

  function handleAdd() {
    void gotoWithContext("/categories/new", {
      label: title,
      href: backHref,
      type: "list"
    });
  }

  const filters = [
    {
      id: "name",
      type: "search" as const,
      label: "Name",
      placeholder: "Search by name..."
    },
    {
      id: "isActive",
      type: "select" as const,
      label: "Status",
      options: [
        { value: "All", label: "All statuses" },
        { value: "true", label: "Active" },
        { value: "false", label: "Inactive" }
      ]
    },
    {
      id: "sort",
      type: "sort" as const,
      label: "Sort",
      sortFields: [
        { key: "name", label: "Name" },
        { key: "weight", label: "Weight" },
        { key: "projectCount", label: "Projects" },
        { key: "createdAt", label: "Created", defaultDirection: "desc" as const }
      ]
    }
  ];

  const canUseCanonicalCategoryOrder = $derived(
    (query.filters?.length ?? 0) === 0 &&
      (query.sort ?? []).every((field) => field.field === "weight")
  );

  const reorderConfig = $derived(
    canUseCanonicalCategoryOrder
      ? {
          enabled: true,
          handler: async (orderedIds: string[]) => {
            await adminCommands.reorderCategories({ ids: orderedIds }, fetch);
          }
        }
      : undefined
  );

  const batchActions = [
    {
      id: "delete",
      label: "Delete",
      tone: "danger" as const,
      icon: "trash-2",
      confirm: {
        title: "Delete categories",
        description: (count: number) =>
          `Are you sure you want to delete ${count} categor${count === 1 ? "y" : "ies"}?`,
        confirmLabel: "Delete categories",
        cancelLabel: "Keep categories"
      },
      handler: handleBatchDelete
    }
  ];

  async function handleReorderError(error: unknown) {
    const message = error instanceof Error ? error.message : String(error);
    toastStore.push({ variant: "error", message });
    return message;
  }
</script>

{#snippet categoryCard(category: CategoryWithCounts, ctx: { selectionMode: boolean; reorderMode: boolean; selected: boolean; onToggle: (selected: boolean) => void; refetch: () => Promise<void> })}
  <CategoryListCard
    {category}
    reorderMode={ctx.reorderMode}
    selectionMode={ctx.selectionMode}
    selected={ctx.selected}
    onSelectionChange={(categoryId, nextSelected) => {
      if (categoryId !== category.id) return;
      ctx.onToggle(nextSelected);
    }}
    onDelete={ctx.selectionMode || ctx.reorderMode ? undefined : async (id) => {
      await handleDeleteCategory(id);
      await ctx.refetch();
    }}
  />
{/snippet}

<EntityListPage
  {title}
  {hideTitle}
  {subtitle}
  {eyebrow}
  {headerLevel}
  {backHref}
  {backLabel}
  {dataLoader}
  presentation="cards"
  renderItem={categoryCard}
  {filters}
  {query}
  {batchActions}
  {onQueryChange}
  reorder={reorderConfig}
  onAdd={handleAdd}
  addLabel="Add category"
  onReorderError={handleReorderError}
/>
