// @vitest-environment jsdom
import { render } from "@solidjs/web";
import { afterEach, expect, it, vi } from "vite-plus/test";
import { createAPI, type API, type Result, type Schema } from "../../api";
import HoverList from "../../components/HoverList";
import ResourceRow from "./ResourceRow";

const { openExternal } = vi.hoisted(() => ({ openExternal: vi.fn() }));
vi.mock("../../native", () => ({ openExternal }));

const savedFile: Schema["SavedFile"] = {
  contentHash: "a".repeat(64),
  originalFilename: "handout.pdf",
  originalSize: 3,
};
const base: Schema["Resource"] = {
  lmsResourceId: "SRS1",
  name: "Handout",
  type: "external",
  status: "unknown",
  archived: false,
  url: "https://example.com/handout",
};
const drive: Schema["Resource"] = {
  ...base,
  url: "https://drive.google.com/file/d/drive_file/view",
  googleDrive: { kind: "file", id: "drive_file" },
};
const folder = {
  ...base,
  name: "Drive folder",
  url: "https://drive.google.com/drive/folders/root?resourcekey=root-key",
  googleDrive: { kind: "folder", id: "root" },
} satisfies Schema["Resource"];
const child = {
  id: "child",
  kind: "folder",
  name: "Subfolder",
  url: "https://drive.google.com/drive/folders/child?resourcekey=child-key",
  observedInLatestRetrieval: true,
} satisfies Schema["GoogleDriveFolderEntry"];
const savedEntry = {
  id: "saved",
  kind: "file",
  name: "Saved PDF",
  observedInLatestRetrieval: false,
  url: "https://drive.google.com/file/d/saved/view",
  savedFile,
} satisfies Schema["GoogleDriveFolderEntry"];
const unsavedEntry = {
  id: "unsaved",
  kind: "file",
  name: "Unsaved PDF",
  observedInLatestRetrieval: true,
  url: "https://drive.google.com/file/d/unsaved/view?resourcekey=file-key",
} satisfies Schema["GoogleDriveFolderEntry"];
const folderListing: Result<"listGoogleDriveFolder"> = {
  completeness: "unknown",
  retrievedAt: "2026-04-01T00:00:00Z",
  folderId: "root",
  entries: [savedEntry, child, unsavedEntry],
};
const api = {
  ...createAPI("/api"),
  download: vi.fn<API["download"]>(async () => ({
    type: "file",
    file: savedFile,
    downloadUrl: "/file",
  })),
  openResource: vi.fn<API["openResource"]>(async () => {}),
  googleDrive: {
    listFolder: vi.fn<API["googleDrive"]["listFolder"]>(async () => folderListing),
    download: vi.fn<API["googleDrive"]["download"]>(async () => ({
      file: savedFile,
      downloadUrl: "/google-drive/files/drive_file/file",
    })),
    openFile: vi.fn<API["googleDrive"]["openFile"]>(async () => {}),
  },
};
const reload = vi.fn();
let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.replaceChildren();
  vi.clearAllMocks();
});

function mount(resource: Schema["Resource"]) {
  dispose = render(
    () => (
      <HoverList>
        <ul class="item-list resource-list">
          <ResourceRow api={api} materialId="SRY1" resource={resource} reload={reload} />
        </ul>
      </HoverList>
    ),
    document.body,
  );
  for (const menu of document.querySelectorAll<HTMLElement>("[popover]")) {
    Object.defineProperty(menu, "hidePopover", { value: vi.fn() });
  }
}
function findButton(label: string, scope: ParentNode = document) {
  const button = [...scope.querySelectorAll("button")].find((b) => b.textContent?.includes(label));
  expect(button).toBeDefined();
  return button!;
}

function click(label: string) {
  findButton(label).click();
}

it("shows a decorative file icon before the resource name", () => {
  mount(base);
  const main = document.querySelector(".resource-main")!;
  const icon = main.querySelector(".lucide-file")!;
  expect(main.firstElementChild).toBe(icon);
  expect(icon.getAttribute("aria-hidden")).toBe("true");
  expect(icon.nextElementSibling?.textContent).toBe(base.name);
  expect(main.querySelector(".lucide-folder-closed")).toBeNull();
});

it("groups secondary actions in a popover and keeps idle feedback empty", () => {
  mount({ ...drive, googleDrive: { kind: "file", id: "drive_file", savedFile } });
  const trigger = document.querySelector<HTMLButtonElement>(".resource-menu-toggle")!;
  const menu = document.querySelector<HTMLElement>(".resource-menu")!;
  expect(trigger.getAttribute("aria-label")).toBe("Handoutの情報と操作");
  expect(trigger.getAttribute("popovertarget")).toBe(menu.id);
  expect(menu.getAttribute("popover")).toBe("auto");
  expect(menu.querySelectorAll("button")).toHaveLength(2);
  expect(menu.querySelector(".resource-info dd")?.textContent).toBe("Google Driveのファイル");
  expect(menu.querySelector("button[autofocus]")?.textContent).toContain("リンクを開く");
  expect(document.querySelector(".resource-heading")?.contains(trigger)).toBe(true);
  expect(document.querySelector(".resource-actions")).toBeNull();
  expect(document.querySelector('[role="status"]')?.textContent).toBe("");
  expect(document.querySelector(".operation-progress")).toBeNull();
});

it.each([
  [{ ...base, type: "file" as const, url: undefined }, "ファイル"],
  [{ ...base, type: "unknown" as const, url: undefined }, "未対応"],
] as const)("keeps metadata accessible without secondary actions: %s", (resource, type) => {
  mount(resource);
  const menu = document.querySelector<HTMLElement>(".resource-menu")!;
  expect(document.querySelector(".resource-menu-toggle")).not.toBeNull();
  expect(menu.hasAttribute("autofocus")).toBe(true);
  expect(menu.querySelector("button")).toBeNull();
  expect(menu.querySelector(".resource-info")?.textContent).toContain(type);
  expect(document.querySelector(".resource-type")).toBeNull();
  expect(document.querySelector('[role="status"]')?.textContent).toBe("");
  expect(document.querySelector(".operation-progress")).toBeNull();
});

it.each([
  ["unviewed", "未閲覧"],
  ["viewed", "閲覧済み"],
  ["unknown", "不明"],
] as const)("puts the %s reading status in the menu", (status, label) => {
  mount({ ...base, status });
  const info = document.querySelector(".resource-info")!;
  expect([...info.querySelectorAll("dt")].map((element) => element.textContent)).toEqual([
    "種類",
    "閲覧状況",
  ]);
  expect([...info.querySelectorAll("dd")].map((element) => element.textContent)).toEqual([
    "外部リンク",
    label,
  ]);
  expect(document.querySelector(".resource-main")?.textContent).not.toContain(label);
  expect(document.querySelector(".resource-archived")).toBeNull();
});

it.each([false, true])("marks private resources beside their name with savedFile=%s", (saved) => {
  mount({
    ...base,
    type: "file",
    url: undefined,
    archived: true,
    savedFile: saved ? savedFile : undefined,
  });
  const main = document.querySelector<HTMLButtonElement>(".resource-main")!;
  const icon = main.querySelector<HTMLElement>(".resource-archived")!;
  expect(icon.getAttribute("role")).toBe("img");
  expect(icon.getAttribute("aria-label")).toBe("非公開");
  expect(icon.title).toBe("現在は公開されていません。過去に取得した資料です。");
  expect(main.querySelector(".budoux-text")?.nextElementSibling).toBe(icon);
  expect(main.disabled).toBe(!saved);
  expect(document.querySelector(".resource-info")?.textContent).toContain(
    "非公開（過去の取得データ）",
  );
  expect(document.querySelector(".resource-row > .muted-note")).toBeNull();
});

it("keeps the live region mounted across downloads and disables the menu until completion", async () => {
  let complete: (() => void) | undefined;
  api.googleDrive.download.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        complete = () => resolve({ file: savedFile, downloadUrl: "/file" });
      }),
  );
  mount({ ...drive, googleDrive: { kind: "file", id: "drive_file", savedFile } });
  const menu = document.querySelector<HTMLElement>(".resource-menu")!;
  const trigger = document.querySelector<HTMLButtonElement>(".resource-menu-toggle")!;
  const feedback = document.querySelector(".operation-feedback")!;
  const status = document.querySelector('[role="status"]')!;
  expect(status).not.toBeNull();
  expect(status.textContent).toBe("");
  expect(status.getAttribute("aria-live")).toBe("polite");
  expect(status.getAttribute("aria-atomic")).toBe("true");
  click("再ダウンロード");
  expect(menu.hidePopover).toHaveBeenCalledOnce();
  await vi.waitFor(() => expect(document.querySelector(".operation-progress")).not.toBeNull());
  expect(trigger.disabled).toBe(true);
  expect(document.querySelector<HTMLButtonElement>(".resource-main")?.disabled).toBe(true);
  expect(document.querySelector('[role="status"]')).toBe(status);
  expect(status.textContent).toBe("読み込み中");
  complete?.();
  await vi.waitFor(() => {
    expect(trigger.disabled).toBe(false);
    expect(status.textContent).toBe("");
  });
  expect(document.querySelector(".operation-feedback")).toBe(feedback);
  expect(document.querySelector('[role="status"]')).toBe(status);
  expect(document.querySelector(".operation-progress")).toBeNull();
  expect(api.googleDrive.openFile).not.toHaveBeenCalled();
});

it("downloads and opens an unsaved LMS file with the default application", async () => {
  mount({ ...base, type: "file", url: undefined });
  click("Handout");
  await vi.waitFor(() => expect(api.openResource).toHaveBeenCalledWith("SRY1", "SRS1"));
  expect(api.download).toHaveBeenCalledOnce();
  expect(api.googleDrive.download).not.toHaveBeenCalled();
  expect(reload).toHaveBeenCalledOnce();
});

it("opens a saved Google Drive file with separate link and redownload actions", async () => {
  mount({ ...drive, googleDrive: { kind: "file", id: "drive_file", savedFile } });
  click("Handout");
  await vi.waitFor(() => expect(api.googleDrive.openFile).toHaveBeenCalledWith("drive_file"));
  expect(api.openResource).not.toHaveBeenCalled();
  await vi.waitFor(() =>
    expect(
      [...document.querySelectorAll("button")].find((b) => b.textContent?.includes("リンクを開く"))
        ?.disabled,
    ).toBe(false),
  );
  click("リンクを開く");
  await vi.waitFor(() => expect(openExternal).toHaveBeenCalledWith(drive.url));
  await vi.waitFor(() =>
    expect(
      [...document.querySelectorAll("button")].find((b) =>
        b.textContent?.includes("再ダウンロード"),
      )?.disabled,
    ).toBe(false),
  );
  click("再ダウンロード");
  await vi.waitFor(() =>
    expect(api.googleDrive.download).toHaveBeenCalledWith(drive.url, expect.anything()),
  );
  expect(api.googleDrive.openFile).toHaveBeenCalledOnce();
  expect(api.download).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(reload).toHaveBeenCalledOnce());
});

it("opens ordinary external links without downloading through either provider", async () => {
  mount(base);
  click("Handout");
  await vi.waitFor(() => expect(openExternal).toHaveBeenCalledWith(base.url));
  expect(api.openResource).not.toHaveBeenCalled();
  expect(api.download).not.toHaveBeenCalled();
  expect(api.googleDrive.download).not.toHaveBeenCalled();
});

it("expands a Google Drive folder inline and keeps the external link action", async () => {
  mount(folder);
  const main = document.querySelector<HTMLButtonElement>(".resource-main")!;
  expect(main.getAttribute("aria-expanded")).toBe("false");
  expect(main.querySelector(".lucide-folder-closed")).not.toBeNull();
  expect(api.googleDrive.listFolder).not.toHaveBeenCalled();
  main.click();
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder")?.textContent).toContain(child.name),
  );
  expect(main.getAttribute("aria-expanded")).toBe("true");
  expect(api.googleDrive.listFolder).toHaveBeenCalledExactlyOnceWith(
    folder.url,
    "auto",
    expect.anything(),
  );
  const menu = document.querySelector(".resource-menu")!;
  expect(menu.querySelector(".resource-info dd")?.textContent).toBe("Google Driveのフォルダー");
  const entryMenu = document.querySelector(".drive-folder .resource-menu")!;
  expect(entryMenu.querySelector(".resource-info dd")?.textContent).toBe("Google Driveのファイル");
  expect(entryMenu.textContent).toContain("最新の取得では未確認");
  expect(entryMenu.textContent).not.toContain("閲覧状況");
  const childRow = findButton(child.name).closest(".resource-row")!;
  expect(childRow.querySelector(".resource-info dd")?.textContent).toBe("Google Driveのフォルダー");
  expect(document.querySelector(".drive-folder")?.textContent).not.toContain(
    "すべての項目が含まれているとは限りません",
  );
  expect(document.querySelector(".drive-folder time")).toBeNull();
  expect(document.querySelector(".drive-folder .refresh-button")).toBeNull();
  expect(api.googleDrive.download).not.toHaveBeenCalled();
  expect(api.download).not.toHaveBeenCalled();
  expect(openExternal).not.toHaveBeenCalled();
  click("リンクを開く");
  await vi.waitFor(() => expect(openExternal).toHaveBeenCalledWith(folder.url));
  await vi.waitFor(() => expect(main.disabled).toBe(false));
  main.click();
  const panel = document.getElementById(main.getAttribute("aria-controls")!)!;
  await vi.waitFor(() => expect(panel.getAttribute("data-expanded")).toBe("false"));
  expect(panel.hasAttribute("inert")).toBe(true);
  expect(main.getAttribute("aria-expanded")).toBe("false");
});

it("expands nested folders under their own rows without replacing the surrounding listing", async () => {
  const peer = {
    ...child,
    id: "peer",
    name: "Peer folder",
    url: "https://drive.google.com/drive/folders/peer",
  };
  const grandchild = {
    ...child,
    id: "grandchild",
    name: "Nested folder",
    url: "https://drive.google.com/drive/folders/grandchild",
  };
  const location = window.location.href;
  api.googleDrive.listFolder
    .mockResolvedValueOnce({ ...folderListing, entries: [...folderListing.entries, peer] })
    .mockResolvedValueOnce({ ...folderListing, folderId: child.id, entries: [grandchild] })
    .mockResolvedValueOnce({ ...folderListing, folderId: grandchild.id, entries: [] })
    .mockResolvedValueOnce({ ...folderListing, folderId: peer.id, entries: [] });
  mount(folder);
  click(folder.name);
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder .resource-row")?.textContent).toContain(
      savedEntry.name,
    ),
  );
  const parentFile = findButton(savedEntry.name);
  const childButton = findButton(child.name);
  const peerButton = findButton(peer.name);
  const childContents = document.getElementById(childButton.getAttribute("aria-controls")!)!;
  expect(childButton.getAttribute("aria-expanded")).toBe("false");
  expect(childContents.getAttribute("data-expanded")).toBe("false");
  expect(childContents.hasAttribute("inert")).toBe(true);
  expect(api.googleDrive.listFolder).toHaveBeenCalledOnce();

  childButton.focus();
  childButton.click();
  await vi.waitFor(() => expect(childContents.textContent).toContain(grandchild.name));
  expect(childButton.getAttribute("aria-expanded")).toBe("true");
  expect(childContents.getAttribute("data-expanded")).toBe("true");
  expect(childContents.hasAttribute("inert")).toBe(false);
  expect(document.activeElement).toBe(childButton);
  expect(childButton.closest("li")?.contains(childContents)).toBe(true);
  expect(findButton(savedEntry.name)).toBe(parentFile);
  expect(peerButton.getAttribute("aria-expanded")).toBe("false");

  findButton(grandchild.name, childContents).click();
  await vi.waitFor(() => expect(childContents.textContent).toContain("取得できた項目はありません"));
  peerButton.click();
  const peerContents = document.getElementById(peerButton.getAttribute("aria-controls")!)!;
  await vi.waitFor(() => expect(peerContents.textContent).toContain("取得できた項目はありません"));
  expect(childContents.textContent).toContain(grandchild.name);

  childButton.click();
  await vi.waitFor(() => expect(childContents.hasAttribute("inert")).toBe(true));
  expect(childButton.getAttribute("aria-expanded")).toBe("false");
  expect(peerButton.getAttribute("aria-expanded")).toBe("true");
  expect(findButton(savedEntry.name)).toBe(parentFile);
  expect(api.googleDrive.listFolder.mock.calls.map(([url, sync]) => [url, sync])).toEqual([
    [folder.url, "auto"],
    [child.url, "auto"],
    [grandchild.url, "auto"],
    [peer.url, "auto"],
  ]);
  expect(window.location.href).toBe(location);
});

it("restores an expanded child when its parent is collapsed and reopened", async () => {
  const nestedFile = { ...savedEntry, name: "Nested PDF" };
  api.googleDrive.listFolder
    .mockResolvedValueOnce(folderListing)
    .mockResolvedValueOnce({ ...folderListing, folderId: child.id, entries: [nestedFile] })
    .mockResolvedValueOnce({
      ...folderListing,
      entries: [{ ...child }, { ...savedEntry, name: "Renamed PDF" }, unsavedEntry],
    });
  mount(folder);
  const parent = findButton(folder.name);
  const parentContents = document.getElementById(parent.getAttribute("aria-controls")!)!;
  parent.click();
  await vi.waitFor(() => expect(parentContents.textContent).toContain(child.name));
  const childButton = findButton(child.name, parentContents);
  childButton.click();
  await vi.waitFor(() => expect(parentContents.textContent).toContain(nestedFile.name));

  parent.click();
  await vi.waitFor(() => expect(parentContents.hasAttribute("inert")).toBe(true));
  expect(parent.getAttribute("aria-expanded")).toBe("false");
  expect(childButton.getAttribute("aria-expanded")).toBe("true");

  parent.click();
  await vi.waitFor(() => expect(parentContents.textContent).toContain("Renamed PDF"));
  expect(parentContents.hasAttribute("inert")).toBe(false);
  expect(findButton(child.name, parentContents)).toBe(childButton);
  expect(childButton.getAttribute("aria-expanded")).toBe("true");
  expect(findButton(nestedFile.name, parentContents).closest("[inert]")).toBeNull();
  expect(api.googleDrive.listFolder.mock.calls.map(([url]) => url)).toEqual([
    folder.url,
    child.url,
    folder.url,
  ]);
});

it("opens saved folder entries and downloads unsaved entries without reloading LMS data", async () => {
  mount(folder);
  click(folder.name);
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder .resource-row")?.textContent).toContain(
      savedEntry.name,
    ),
  );
  click(savedEntry.name);
  await vi.waitFor(() => expect(api.googleDrive.openFile).toHaveBeenCalledWith(savedEntry.id));
  expect(api.googleDrive.download).not.toHaveBeenCalled();
  click(unsavedEntry.name);
  await vi.waitFor(() => expect(api.googleDrive.openFile).toHaveBeenCalledWith(unsavedEntry.id));
  expect(api.googleDrive.download).toHaveBeenCalledExactlyOnceWith(
    unsavedEntry.url,
    expect.anything(),
  );
  expect(
    findButton(unsavedEntry.name).closest(".resource-row")?.querySelector(".resource-info")
      ?.textContent,
  ).toContain("保存済み");
  click(unsavedEntry.name);
  await vi.waitFor(() => expect(api.googleDrive.openFile).toHaveBeenCalledTimes(3));
  expect(api.googleDrive.download).toHaveBeenCalledOnce();
  expect(api.download).not.toHaveBeenCalled();
  expect(reload).not.toHaveBeenCalled();
});

it("keeps the last listing when a refresh fails and shows the next successful result", async () => {
  api.googleDrive.listFolder
    .mockResolvedValueOnce(folderListing)
    .mockRejectedValueOnce(new Error("folder refresh failed"))
    .mockResolvedValueOnce({ ...folderListing, entries: [] });
  mount(folder);
  click(folder.name);
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder .resource-row")?.textContent).toContain(
      savedEntry.name,
    ),
  );
  const menu = document.querySelector<HTMLElement>(".resource-menu")!;
  const refresh = findButton("再取得", menu);
  refresh.click();
  await vi.waitFor(() =>
    expect(document.querySelector('[role="alert"]')?.textContent).toContain(
      "folder refresh failed",
    ),
  );
  expect(api.googleDrive.listFolder).toHaveBeenNthCalledWith(
    2,
    folder.url,
    "true",
    expect.anything(),
  );
  expect(document.querySelector(".drive-folder .resource-row")?.textContent).toContain(
    savedEntry.name,
  );
  refresh.click();
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder")?.textContent).toContain(
      "取得できた項目はありません",
    ),
  );
  expect(document.querySelector('[role="alert"]')).toBeNull();
  expect(document.querySelector(".drive-folder .resource-row")).toBeNull();
});

it("forces retrieval and expands a closed folder from its resource menu", async () => {
  mount(folder);
  const main = document.querySelector(".resource-main")!;
  const menu = document.querySelector<HTMLElement>(".resource-menu")!;
  expect(main.getAttribute("aria-expanded")).toBe("false");
  findButton("再取得", menu).click();
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder .resource-list")).not.toBeNull(),
  );
  expect(main.getAttribute("aria-expanded")).toBe("true");
  expect(api.googleDrive.listFolder).toHaveBeenCalledExactlyOnceWith(
    folder.url,
    "true",
    expect.anything(),
  );
});

it("uses the resource menu to open links and redownload files inside folders", async () => {
  mount(folder);
  click(folder.name);
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder .resource-list")).not.toBeNull(),
  );
  const main = findButton(savedEntry.name);
  expect(main.classList.contains("resource-main")).toBe(true);
  const row = main.closest(".resource-row")!;
  const menu = row.querySelector<HTMLElement>(".resource-menu")!;
  const trigger = row.querySelector<HTMLButtonElement>(".resource-menu-toggle")!;
  expect(trigger.getAttribute("popovertarget")).toBe(menu.id);
  Object.defineProperty(menu, "hidePopover", { value: vi.fn() });
  findButton("リンクを開く", menu).click();
  await vi.waitFor(() => expect(openExternal).toHaveBeenCalledWith(savedEntry.url));
  const redownload = findButton("再ダウンロード", menu);
  await vi.waitFor(() => expect(redownload.disabled).toBe(false));
  redownload.click();
  await vi.waitFor(() =>
    expect(api.googleDrive.download).toHaveBeenCalledExactlyOnceWith(
      savedEntry.url,
      expect.anything(),
    ),
  );
  expect(api.googleDrive.openFile).not.toHaveBeenCalled();
  expect(reload).not.toHaveBeenCalled();
});

it("shows an initial listing error instead of an empty folder and allows retrying", async () => {
  api.googleDrive.listFolder.mockRejectedValueOnce(new Error("ログインが必要です"));
  mount(folder);
  click(folder.name);
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder [role='alert']")?.textContent).toBe(
      "ログインが必要です",
    ),
  );
  expect(api.googleDrive.listFolder).toHaveBeenCalledExactlyOnceWith(
    folder.url,
    "auto",
    expect.anything(),
  );
  expect(document.querySelector(".drive-folder .resource-list")).toBeNull();
  findButton("再取得", document.querySelector(".resource-menu")!).click();
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder .resource-row")).not.toBeNull(),
  );
  expect(api.googleDrive.listFolder).toHaveBeenNthCalledWith(
    2,
    folder.url,
    "true",
    expect.anything(),
  );
  expect(document.querySelector(".drive-folder [role='alert']")).toBeNull();
});

it("detaches from an in-progress folder listing when the panel is collapsed", async () => {
  api.googleDrive.listFolder.mockImplementationOnce(
    (_url, _sync, options) =>
      new Promise((_resolve, reject) => {
        const signal = options?.signal;
        signal?.addEventListener("abort", () => reject(signal.reason), { once: true });
      }),
  );
  mount(folder);
  const main = document.querySelector<HTMLButtonElement>(".resource-main")!;
  main.click();
  await vi.waitFor(() =>
    expect(document.querySelector(".drive-folder .operation-progress")?.textContent).toContain(
      "読み込み中",
    ),
  );
  const signal = api.googleDrive.listFolder.mock.calls[0][2]!.signal!;
  const refresh = findButton("再取得", document.querySelector(".resource-menu")!);
  expect(refresh.disabled).toBe(true);
  main.click();
  await vi.waitFor(() => expect(signal.aborted).toBe(true));
  expect(document.querySelector(".drive-folder")).toBeNull();
  expect(refresh.disabled).toBe(false);
});

it("shows Google Drive failures without losing the saved file", async () => {
  api.googleDrive.download.mockRejectedValueOnce(new Error("download failed"));
  mount({ ...drive, googleDrive: { kind: "file", id: "drive_file", savedFile } });
  const status = document.querySelector('[role="status"]')!;
  expect(status).not.toBeNull();
  click("再ダウンロード");
  await vi.waitFor(() =>
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("download failed"),
  );
  expect(document.querySelector('[role="status"]')).toBe(status);
  expect(status.textContent).toBe("");
  expect(api.googleDrive.openFile).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(reload).toHaveBeenCalledOnce());
  click("Handout");
  await vi.waitFor(() => {
    expect(api.googleDrive.openFile).toHaveBeenCalledWith("drive_file");
    expect(document.querySelector('[role="alert"]')).toBeNull();
    expect(status.textContent).toBe("");
  });
  expect(document.querySelector('[role="status"]')).toBe(status);
});

it.each([false, true])(
  "downloads Google Drive files independently of LMS archival: %s",
  async (archived) => {
    mount({ ...drive, archived });
    click("Handout");
    await vi.waitFor(() => expect(api.googleDrive.openFile).toHaveBeenCalledWith("drive_file"));
    expect(api.googleDrive.download).toHaveBeenCalledWith(drive.url, expect.anything());
    expect(api.download).not.toHaveBeenCalled();
    expect(api.openResource).not.toHaveBeenCalled();
  },
);

it("opens archived saved Google Drive files without downloading", async () => {
  mount({ ...drive, archived: true, googleDrive: { kind: "file", id: "drive_file", savedFile } });
  click("Handout");
  await vi.waitFor(() => expect(api.googleDrive.openFile).toHaveBeenCalledWith("drive_file"));
  expect(api.googleDrive.download).not.toHaveBeenCalled();
  expect(api.download).not.toHaveBeenCalled();
  await vi.waitFor(() =>
    expect(
      [...document.querySelectorAll("button")].find((b) =>
        b.textContent?.includes("再ダウンロード"),
      )?.disabled,
    ).toBe(false),
  );
  click("再ダウンロード");
  await vi.waitFor(() => expect(api.googleDrive.download).toHaveBeenCalledOnce());
  expect(api.download).not.toHaveBeenCalled();
});

it("opens archived saved LMS files without contacting the LMS", async () => {
  mount({ ...base, type: "file", url: undefined, savedFile, archived: true });
  click("Handout");
  await vi.waitFor(() => expect(api.openResource).toHaveBeenCalledWith("SRY1", "SRS1"));
  expect(api.download).not.toHaveBeenCalled();
});

it("opens an archived external link without attempting to download", async () => {
  mount({ ...base, archived: true });
  click("Handout");
  await vi.waitFor(() => expect(openExternal).toHaveBeenCalledWith(base.url));
  expect(api.download).not.toHaveBeenCalled();
});
