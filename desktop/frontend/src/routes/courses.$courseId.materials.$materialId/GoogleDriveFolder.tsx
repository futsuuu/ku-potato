import { type Component, For, Show } from "solid-js";
import type { API, Schema, Status } from "../../api";
import Progress from "../../components/Progress";

export default function GoogleDriveFolder(props: {
  api: API;
  name: string;
  entries?: Schema["GoogleDriveFolderEntry"][];
  pending: boolean;
  error: string;
  status?: Status;
  EntryRow: Component<{ api: API; entry: Schema["GoogleDriveFolderEntry"] }>;
}) {
  return (
    <section class="drive-folder" aria-label={`${props.name}の内容`}>
      <Progress pending={props.pending} error={props.error} status={props.status} />
      <Show when={props.entries}>
        {(entries) => (
          <ul class="item-list resource-list">
            <For
              each={entries()}
              keyed={(entry) => entry.id}
              fallback={<li class="no-content">取得できた項目はありません。</li>}
            >
              {(entry) => <props.EntryRow api={props.api} entry={entry()} />}
            </For>
          </ul>
        )}
      </Show>
    </section>
  );
}
