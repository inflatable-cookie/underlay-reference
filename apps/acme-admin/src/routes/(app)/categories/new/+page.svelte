<script lang="ts">
import {
  type SpaFormResult
} from "@inflatable-cookie/underlay/patterns";
import { EntityFormPage } from "@inflatable-cookie/underlay/templates";
import {
  consumeNavigationContext
} from "@inflatable-cookie/underlay/runtime/navigation";
import {
  goto } from "$app/navigation";
  import { adminCommands } from "@api-client";
  import { resolveRedirectTo } from "@inflatable-cookie/underlay/client/route-protection";
  import { extractApiError } from "#lib/utils/api-errors.js";
  import CategoryForm from "#lib/forms/CategoryForm.svelte";
  import { DEFAULT_CATEGORY_COLOR, parseCategoryFormData } from "#lib/forms/category-form.js";
    
  // Navigation context
  const defaultBackHref = "/categories";
  const { backInfo, returnTo } = consumeNavigationContext("Back to categories", defaultBackHref);

  // Form state
  let success = $state<boolean | null>(null);
  let error = $state<string | null>(null);
  let fieldErrors = $state<Record<string, string> | null>(null);
  let formValues = $state<Record<string, unknown> | undefined>(undefined);
  let intent = $state<"save" | "save-close">("save-close");

  // Slug validation function
  async function validateSlug(slug: string) {
    return await adminCommands.validateField(
      {
        entity: "category",
        field: "slug",
        value: slug
      },
      window.fetch.bind(window)
    );
  }

  /**
   * Handle form submission.
   */
  async function handleSubmit(formData: FormData): Promise<SpaFormResult> {
    const {
      name,
      slug,
      description,
      color,
      isActive,
      intent: formIntent,
      returnTo: formReturnTo
    } = parseCategoryFormData(formData, { defaultSlugFromName: true });

    const buildValues = () => ({
      name,
      slug,
      description,
      color,
      isActive,
      intent: formIntent
    });

    // Validate required fields
    const errors: Record<string, string> = {};
    if (!name) errors.name = "Name is required";
    if (!slug) errors.slug = "Slug is required";

    if (Object.keys(errors).length > 0) {
      return {
        success: false,
        error: "Please fill in all required fields",
        fieldErrors: errors,
        values: buildValues()
      };
    }

    try {
      const category = await adminCommands.createCategory(
        { name, slug, description, color, isActive },
        fetch
      );

      if (formIntent === "save-close") {
        const redirectTarget = resolveRedirectTo(formReturnTo, "/categories");
        return { success: true, redirectTo: redirectTarget };
      }

      // After save, redirect to edit page for the new category
      return { success: true, redirectTo: `/categories/${category.id}/edit` };
    } catch (e) {
      const { message, fieldErrors: apiFieldErrors } = extractApiError(e, "Failed to create category");
      return {
        success: false,
        error: message,
        fieldErrors: apiFieldErrors,
        values: buildValues()
      };
    }
  }

  /**
   * Handle form submission result.
   */
  function handleResult(result: SpaFormResult) {
    success = result.success;
    error = result.error ?? null;
    fieldErrors = result.fieldErrors ?? null;
    formValues = result.values as Record<string, unknown> | undefined;
  }
</script>

<EntityFormPage
  section="Categories"
  title="New category"
  subtitle="Create a new category to organize your projects"
  backHref={backInfo.href}
  backLabel={backInfo.label}
  backIsContextual={backInfo.isContextual ?? false}
  success={success === true}
  successMessage="Category created successfully."
  error={success === false && !fieldErrors ? error : null}
  {fieldErrors}
  onSubmit={handleSubmit}
  onResult={handleResult}
  navigate={goto}
>
  <CategoryForm
    mode="create"
    validateSlug={validateSlug}
    values={{
      name: typeof formValues?.name === "string" ? formValues.name : "",
      slug: typeof formValues?.slug === "string" ? formValues.slug : "",
      description: typeof formValues?.description === "string" ? formValues.description : "",
      color: typeof formValues?.color === "string" ? formValues.color : DEFAULT_CATEGORY_COLOR,
      isActive: typeof formValues?.isActive === "boolean" ? formValues.isActive : true
    }}
    errors={fieldErrors}
    cancelHref={backInfo.href}
    {returnTo}
    bind:intent
  />
</EntityFormPage>
