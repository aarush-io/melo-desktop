<script lang="ts">
  let { title }: { title: string } = $props();
</script>

<section>
  <h1>{title}</h1>
  <p>This screen arrives in a later milestone.</p>
</section>

<style>
  h1 {
    font-size: var(--text-2xl);
    margin-bottom: var(--space-3);
  }

  p {
    color: var(--text-secondary);
  }
</style>
