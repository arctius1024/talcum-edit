<script lang="ts">
  import * as api from "./api.ts";
  import { BACKUP_INTERVALS, backupTime, formatSize } from "./backups.ts";
  import { formatTime } from "./snapshots.ts";

  let {
    root,
    config,
    running,
    error,
    status,
    revision,
    onChooseFolder,
    onTurnOff,
    onSetInterval,
    onBackUp,
    onRestore,
    onRestoreCopy,
    onClose,
  }: {
    root: string;
    config: api.BackupConfig;
    /** Whether a backup is being made. */
    running: boolean;
    /** Why the last backup failed, or "". */
    error: string;
    /** Outcome of the last successful backup or check, or "". */
    status: string;
    /** Changes when a backup finishes, to reload the list. */
    revision: number;
    onChooseFolder: () => void;
    onTurnOff: () => void;
    onSetInterval: (minutes: number) => void;
    onBackUp: () => void;
    /** Puts this project back as it was in a backup, after confirming. */
    onRestore: (backup: api.Backup) => Promise<void>;
    /** Restores a backup into a folder the user picks, and opens it. */
    onRestoreCopy: (backup: api.Backup) => Promise<void>;
    onClose: () => void;
  } = $props();

  let backups = $state<api.Backup[] | null>(null);
  let listError = $state("");
  let restoring = $state(false);
  let panel: HTMLDivElement;

  const intervals = $derived(
    BACKUP_INTERVALS.some((i) => i.minutes === config.intervalMinutes)
      ? BACKUP_INTERVALS
      : [{ minutes: config.intervalMinutes, label: `Every ${config.intervalMinutes} minutes` }, ...BACKUP_INTERVALS],
  );

  $effect(() => {
    void revision;
    const folder = config.folder;
    let stale = false;
    if (!folder) {
      backups = null;
      listError = "";
      return;
    }
    api.listBackups(root, folder).then(
      (list) => {
        if (stale) return;
        backups = list;
        listError = "";
      },
      (e) => {
        if (stale) return;
        backups = [];
        listError = String(e);
      },
    );
    return () => (stale = true);
  });

  async function restore(backup: api.Backup, action: typeof onRestore) {
    restoring = true;
    try {
      await action(backup);
    } finally {
      restoring = false;
    }
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  }

  $effect(() => panel.querySelector<HTMLElement>("footer button")?.focus());
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="backup-title" inert={restoring} bind:this={panel}>
    <header>
      <h2 id="backup-title">Backups</h2>
      <button class="close" title="Close (Esc)" onclick={onClose}>✕</button>
    </header>

    {#if config.folder}
      <div class="setting">
        <span class="label">Folder</span>
        <span class="path" title={config.folder}>{config.folder}</span>
        <button class="action" onclick={onChooseFolder}>Change…</button>
        <button class="action" title="Stops backing up; existing backups are kept" onclick={onTurnOff}>Turn off</button>
      </div>
      <label class="setting">
        <span class="label">Back up</span>
        <select value={config.intervalMinutes} onchange={(e) => onSetInterval(Number(e.currentTarget.value))}>
          {#each intervals as { minutes, label } (minutes)}
            <option value={minutes}>{label}</option>
          {/each}
        </select>
      </label>

      <ul class="list">
        {#each backups ?? [] as backup (backup.name)}
          <li>
            <span class="when" title={backup.path}>{formatTime(backupTime(backup.name))}</span>
            <span class="meta">{backup.words.toLocaleString()} words · {formatSize(backup.bytes)}</span>
            <button class="action" disabled={restoring} onclick={() => restore(backup, onRestore)}>Restore…</button>
            <button
              class="action"
              title="Restore into another folder, leaving this project as it is"
              disabled={restoring}
              onclick={() => restore(backup, onRestoreCopy)}
            >
              Open a copy…
            </button>
          </li>
        {:else}
          <li class="meta">{backups ? "No backups yet." : "Loading…"}</li>
        {/each}
      </ul>
      <p class="meta">
        Restoring backs up the project as it is now first, so it can be undone. Talcum keeps the 20 newest backups, then the last of each day for 30 days and of each month for good. Files Talcum doesn't use aren't
        backed up.
      </p>
    {:else}
      <p>
        Talcum can keep dated copies of this project in another folder, ideally on another drive or in a synced folder.
        It backs up when you open and close the project and while you write, if anything changed.
      </p>
    {/if}

    <footer>
      <span class={["result", { error: error || listError }]} role="status">
        {error || listError || (running ? "" : status)}
      </span>
      {#if config.folder}
        <button class="action primary" disabled={running} onclick={onBackUp}>
          {running ? "Backing up…" : "Back up now"}
        </button>
      {:else}
        <button class="action primary" onclick={onChooseFolder}>Choose a backup folder…</button>
      {/if}
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.25);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
    width: min(36rem, 94vw);
    max-height: 80vh;
    padding: 1rem 1.1rem;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 0.2);
    font-size: 0.85rem;
  }

  header,
  footer,
  .setting,
  li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
  }

  p {
    margin: 0;
    line-height: 1.5;
  }

  .close {
    color: var(--fg-muted);
    padding: 0.1rem 0.3rem;
    border-radius: 3px;
  }

  .close:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 10%, transparent);
  }

  .label {
    width: 4rem;
    flex-shrink: 0;
    color: var(--fg-muted);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  select {
    color: var(--fg);
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0.3rem 0.4rem;
    font: inherit;
  }

  .list {
    flex: 1;
    min-height: 6rem;
    overflow-y: auto;
    margin: 0;
    padding: 0;
    list-style: none;
    border-block: 1px solid var(--border);
  }

  li {
    padding: 0.35rem 0.2rem;
  }

  .when {
    width: 11rem;
  }

  .meta {
    flex: 1;
    color: var(--fg-muted);
    font-size: 0.75rem;
  }

  p.meta {
    flex: none;
  }

  .action {
    flex-shrink: 0;
    padding: 0.25rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 5px;
    background: var(--bg-panel);
  }

  .action:disabled {
    opacity: 0.5;
  }

  .primary:not(:disabled) {
    color: var(--bg);
    background: var(--accent);
    border-color: var(--accent);
  }

  .result {
    flex: 1;
  }

  .error {
    color: #c0392b;
  }
</style>
