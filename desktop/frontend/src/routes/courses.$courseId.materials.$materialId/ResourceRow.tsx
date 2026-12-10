import { createSignal, createUniqueId, Show, untrack } from "solid-js";
import Download from "@lucide/solid/icons/download";
import ExternalLink from "@lucide/solid/icons/external-link";
import Ellipsis from "@lucide/solid/icons/ellipsis";
import EyeOff from "@lucide/solid/icons/eye-off";
import File from "@lucide/solid/icons/file";
import FolderClosed from "@lucide/solid/icons/folder-closed";
import FolderOpen from "@lucide/solid/icons/folder-open";
import RotateCw from "@lucide/solid/icons/rotate-cw";
import type { JSX } from "@solidjs/web";
import type { API, Result, Schema } from "../../api";
import { createOperation } from "../../operation";
import { openExternal } from "../../native";
import Progress from "../../components/Progress";
import BudouxText from "../../components/BudouxText";
import GoogleDriveFolder from "./GoogleDriveFolder";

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

type ResourceRowProps = { api: API } & (
  | {
      resource: Schema["Resource"];
      materialId: string;
      reload: () => void;
      entry?: never;
    }
  | {
      entry: Schema["GoogleDriveFolderEntry"];
      resource?: never;
      materialId?: never;
      reload?: never;
    }
);

export default function ResourceRow(props: ResourceRowProps) {
  const operation = createOperation<void>();
  const listing = createOperation<Result<"listGoogleDriveFolder">>();
  const menuId = createUniqueId();
  const folderPanelId = createUniqueId();
  const [expandedFolderId, setExpandedFolderId] = createSignal<string>();
  const [downloadedDriveId, setDownloadedDriveId] = createSignal<string>();
  const item = () => (props.resource === undefined ? props.entry : props.resource);
  const drive = () => props.entry ?? props.resource?.googleDrive;
  const folder = () => {
    const target = drive();
    return target?.kind === "folder" ? target : undefined;
  };
  const folderUrl = () => (folder() ? item().url : undefined);
  const folderExpanded = () => {
    const id = expandedFolderId();
    return id !== undefined && id === folder()?.id;
  };
  const folderEntries = () => {
    const contents = listing.data();
    return contents && contents.folderId === folder()?.id ? contents.entries : undefined;
  };
  const hasLink = () => !!item().url && (!!props.entry || props.resource?.type === "external");
  const hasSavedDriveFile = () => {
    const target = drive();
    return target?.kind === "file" && (!!target.savedFile || target.id === downloadedDriveId());
  };

  async function download(openAfter = true) {
    const { api, materialId, resource, reload, target, url } = untrack(() => ({
      api: props.api,
      materialId: props.materialId,
      resource: props.resource,
      reload: props.reload,
      target: drive(),
      url: item().url,
    }));
    await operation.run(async (observe) => {
      if (target?.kind === "file") {
        await api.googleDrive.download(url!, observe);
        if (observe.signal?.aborted) return;
        setDownloadedDriveId(target.id);
        if (openAfter) await api.googleDrive.openFile(target.id);
      } else if (resource && materialId !== undefined) {
        const result = await api.download(materialId, resource.lmsResourceId, observe);
        if (result.type === "external") {
          if (openAfter) await openExternal(result.url);
        } else if (openAfter) {
          await api.openResource(materialId, resource.lmsResourceId);
        }
      }
    });
    reload?.();
  }

  function loadFolder(sync: "auto" | "true") {
    const { api, id, url } = untrack(() => ({
      api: props.api,
      id: folder()?.id,
      url: folderUrl(),
    }));
    if (!id || !url) return;
    setExpandedFolderId(id);
    void listing.run((observe) => api.googleDrive.listFolder(url, sync, observe));
  }

  async function open() {
    const { api, materialId, resource, target, saved } = untrack(() => ({
      api: props.api,
      materialId: props.materialId,
      resource: props.resource,
      target: drive(),
      saved: hasSavedDriveFile(),
    }));
    if (target?.kind === "folder") {
      if (untrack(folderExpanded)) {
        setExpandedFolderId(undefined);
        listing.cancel();
      } else {
        loadFolder("auto");
      }
    } else if (target?.kind === "file") {
      if (saved) await operation.run(async () => api.googleDrive.openFile(target.id));
      else await download();
    } else if (resource && materialId !== undefined) {
      if (resource.savedFile) {
        await operation.run(async () => api.openResource(materialId, resource.lmsResourceId));
      } else if (resource.archived || resource.type !== "file") {
        await operation.run(async () => openExternal(resource.url!));
      } else {
        await download();
      }
    }
  }

  return (
    <li class="resource-row">
      <div class="resource-heading">
        <button
          class="resource-main"
          aria-expanded={folderUrl() ? (folderExpanded() ? "true" : "false") : undefined}
          aria-controls={folderUrl() ? folderPanelId : undefined}
          disabled={
            operation.pending() ||
            (!!folder() && !folderUrl()) ||
            (!hasSavedDriveFile() &&
              !props.resource?.savedFile &&
              (props.resource?.archived || props.resource?.type === "unknown") &&
              !item().url)
          }
          onClick={() => void open()}
        >
          <Show when={folder()} fallback={<File class="icon" aria-hidden="true" />}>
            <Show
              when={folderExpanded()}
              fallback={<FolderClosed class="icon" aria-hidden="true" />}
            >
              <FolderOpen class="icon" aria-hidden="true" />
            </Show>
          </Show>
          <BudouxText text={item().name} />
          <Show when={props.resource?.archived}>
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
          aria-label={`${item().name}の情報と操作`}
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
          aria-label={`${item().name}の情報と操作`}
          tabindex="-1"
          autofocus={!hasLink() && !folderUrl() && !hasSavedDriveFile()}
        >
          <dl class="resource-info">
            <dt>種類</dt>
            <dd>
              {drive()
                ? folder()
                  ? "Google Driveのフォルダー"
                  : "Google Driveのファイル"
                : props.resource?.type === "file"
                  ? "ファイル"
                  : props.resource?.type === "external"
                    ? "外部リンク"
                    : "未対応"}
            </dd>
            <Show when={props.resource?.status}>
              {(status) => (
                <>
                  <dt>閲覧状況</dt>
                  <dd>{resourceStatuses[status()]}</dd>
                </>
              )}
            </Show>
            <Show when={hasSavedDriveFile()}>
              <dt>保存状態</dt>
              <dd>保存済み</dd>
            </Show>
            <Show when={props.entry?.observedInLatestRetrieval === false}>
              <dt>取得状況</dt>
              <dd>最新の取得では未確認</dd>
            </Show>
            <Show when={props.resource?.archived}>
              <dt>公開状態</dt>
              <dd>非公開（過去の取得データ）</dd>
            </Show>
          </dl>
          <Show when={hasLink()}>
            <ResourceActionButton
              disabled={operation.pending()}
              autofocus={true}
              onClick={() => {
                const url = item().url!;
                void operation.run(async () => openExternal(url));
              }}
            >
              <ExternalLink class="icon" aria-hidden="true" />
              リンクを開く
            </ResourceActionButton>
          </Show>
          <Show when={folderUrl()}>
            <ResourceActionButton
              disabled={listing.pending() || operation.pending()}
              autofocus={!hasLink()}
              onClick={() => loadFolder("true")}
            >
              <RotateCw class="icon" aria-hidden="true" />
              再取得
            </ResourceActionButton>
          </Show>
          <Show when={hasSavedDriveFile()}>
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
      <Show when={folderUrl()}>
        <div
          id={folderPanelId}
          class="drive-folder-panel"
          data-expanded={folderExpanded() ? "true" : "false"}
          inert={!folderExpanded()}
        >
          <div class="drive-folder-panel-content">
            <Show when={folderExpanded() || folderEntries() || listing.error()}>
              <GoogleDriveFolder
                api={props.api}
                name={item().name}
                entries={folderEntries()}
                pending={listing.pending()}
                error={listing.error()}
                status={listing.status()}
                EntryRow={ResourceRow}
              />
            </Show>
          </div>
        </div>
      </Show>
      <Progress
        pending={operation.pending()}
        error={operation.error()}
        status={operation.status()}
      />
    </li>
  );
}
