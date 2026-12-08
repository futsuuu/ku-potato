import { createUniqueId, Show, untrack } from "solid-js";
import Download from "@lucide/solid/icons/download";
import ExternalLink from "@lucide/solid/icons/external-link";
import Ellipsis from "@lucide/solid/icons/ellipsis";
import EyeOff from "@lucide/solid/icons/eye-off";
import File from "@lucide/solid/icons/file";
import type { JSX } from "@solidjs/web";
import type { API, Schema } from "../../api";
import { createOperation } from "../../operation";
import { openExternal } from "../../native";
import Progress from "../../components/Progress";
import BudouxText from "../../components/BudouxText";

const resourceStatuses: Record<Schema["ResourceStatus"], string> = {
  unviewed: "未閲覧",
  viewed: "閲覧済み",
  unknown: "不明",
};

function ResourceActionButton(props: {
  disabled: boolean;
  autofocus: boolean;
  onClick: () => void;
  children: JSX.Element;
}) {
  return (
    <button
      class="resource-action"
      disabled={props.disabled}
      autofocus={props.autofocus}
      onClick={(event) => {
        event.currentTarget.closest<HTMLElement>("[popover]")!.hidePopover();
        props.onClick();
      }}
    >
      {props.children}
    </button>
  );
}

export default function ResourceRow(props: {
  api: API;
  materialId: string;
  resource: Schema["Resource"];
  reload: () => void;
}) {
  const operation = createOperation<void>();
  const menuId = createUniqueId();
  const hasLink = () => props.resource.type === "external" && !!props.resource.url;
  const canRedownload = () =>
    props.resource.googleDrive?.kind === "file" && !!props.resource.googleDrive.savedFile;
  const savedFile = () =>
    props.resource.googleDrive?.kind === "file"
      ? props.resource.googleDrive.savedFile
      : props.resource.savedFile;
  async function download(openAfter = true) {
    const { api, materialId, resource, reload } = untrack(() => ({
      api: props.api,
      materialId: props.materialId,
      resource: props.resource,
      reload: props.reload,
    }));
    await operation.run(async (observe) => {
      if (resource.googleDrive?.kind === "file") {
        await api.googleDrive.download(resource.url!, observe);
        if (openAfter) await api.googleDrive.openFile(resource.googleDrive.id);
        return;
      }
      const result = await api.download(materialId, resource.lmsResourceId, observe);
      if (result.type === "external") {
        if (openAfter) await openExternal(result.url);
        return;
      }
      if (openAfter) await api.openResource(materialId, resource.lmsResourceId);
    });
    reload();
  }
  async function open() {
    const { api, materialId, resource } = untrack(() => ({
      api: props.api,
      materialId: props.materialId,
      resource: props.resource,
    }));
    if (resource.googleDrive?.kind === "file" && resource.googleDrive.savedFile) {
      const id = resource.googleDrive.id;
      await operation.run(async () => api.googleDrive.openFile(id));
    } else if (resource.savedFile) {
      await operation.run(async () => api.openResource(materialId, resource.lmsResourceId));
    } else if (
      (resource.archived && resource.googleDrive?.kind !== "file") ||
      resource.type === "unknown" ||
      (resource.type === "external" && resource.googleDrive?.kind !== "file")
    ) {
      await operation.run(async () => openExternal(resource.url!));
    } else {
      await download();
    }
  }
  return (
    <li class="resource-row">
      <div class="resource-heading">
        <button
          class="resource-main"
          disabled={
            operation.pending() ||
            (!savedFile() &&
              (props.resource.archived || props.resource.type === "unknown") &&
              !props.resource.url)
          }
          onClick={() => void open()}
        >
          <File class="icon" aria-hidden="true" />
          <BudouxText text={props.resource.name} />
          <Show when={props.resource.archived}>
            <span
              class="resource-archived"
              role="img"
              aria-label="非公開"
              title="現在は公開されていません。過去に取得した資料です。"
            >
              <EyeOff class="icon" aria-hidden="true" />
            </span>
          </Show>
        </button>
        <button
          class="resource-menu-toggle"
          popovertarget={menuId}
          aria-label={`${props.resource.name}の情報と操作`}
          title="資料の情報と操作"
          disabled={operation.pending()}
        >
          <Ellipsis class="icon" aria-hidden="true" />
        </button>
        <div
          id={menuId}
          popover="auto"
          class="resource-menu"
          role="group"
          aria-label={`${props.resource.name}の情報と操作`}
          tabindex="-1"
          autofocus={!hasLink() && !canRedownload()}
        >
          <dl class="resource-info">
            <dt>種類</dt>
            <dd>
              {props.resource.googleDrive
                ? "Google Drive"
                : props.resource.type === "file"
                  ? "ファイル"
                  : props.resource.type === "external"
                    ? "外部リンク"
                    : "未対応"}
            </dd>
            <dt>閲覧状況</dt>
            <dd>{resourceStatuses[props.resource.status]}</dd>
            <Show when={props.resource.archived}>
              <dt>公開状態</dt>
              <dd>非公開（過去の取得データ）</dd>
            </Show>
          </dl>
          <Show when={hasLink()}>
            <ResourceActionButton
              disabled={operation.pending()}
              autofocus={true}
              onClick={() => {
                const url = props.resource.url!;
                void operation.run(async () => openExternal(url));
              }}
            >
              <ExternalLink class="icon" aria-hidden="true" />
              リンクを開く
            </ResourceActionButton>
          </Show>
          <Show when={canRedownload()}>
            <ResourceActionButton
              disabled={operation.pending()}
              autofocus={!hasLink()}
              onClick={() => void download(false)}
            >
              <Download class="icon" aria-hidden="true" />
              再ダウンロード
            </ResourceActionButton>
          </Show>
        </div>
      </div>
      <Show when={operation.pending() || operation.error()}>
        <Progress
          pending={operation.pending()}
          error={operation.error()}
          status={operation.status()}
        />
      </Show>
    </li>
  );
}
