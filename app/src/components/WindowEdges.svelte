<script lang="ts">
  // Grips along the window's edges and corners for sizing it. With no system frame, the
  // page's scrollbar and the player bar would otherwise sit where the right and bottom
  // grips belong.
  import { appWindow, type Edge } from "../lib/window.svelte";

  const edges: Edge[] = ["North", "South", "East", "West", "NorthEast", "NorthWest", "SouthEast", "SouthWest"];
</script>

{#if !appWindow.maximized && !appWindow.fullscreen}
  {#each edges as edge (edge)}
    <div
      class="edge {edge.toLowerCase()}"
      aria-hidden="true"
      onpointerdown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        appWindow.resize(edge);
      }}
    ></div>
  {/each}
{/if}

<style>
  .edge {
    position: fixed;
    z-index: 100;
  }

  .north,
  .south {
    left: 8px;
    right: 8px;
    height: 4px;
  }

  .east,
  .west {
    top: 8px;
    bottom: 8px;
    width: 5px;
  }

  .north {
    top: 0;
    cursor: ns-resize;
  }

  .south {
    bottom: 0;
    cursor: ns-resize;
  }

  .east {
    right: 0;
    cursor: ew-resize;
  }

  .west {
    left: 0;
    cursor: ew-resize;
  }

  .northeast,
  .northwest,
  .southeast,
  .southwest {
    width: 10px;
    height: 10px;
  }

  .northeast {
    top: 0;
    right: 0;
    cursor: nesw-resize;
  }

  .southwest {
    bottom: 0;
    left: 0;
    cursor: nesw-resize;
  }

  .northwest {
    top: 0;
    left: 0;
    cursor: nwse-resize;
  }

  .southeast {
    bottom: 0;
    right: 0;
    cursor: nwse-resize;
  }
</style>
