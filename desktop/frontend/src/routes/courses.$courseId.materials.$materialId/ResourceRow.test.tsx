// @vitest-environment jsdom
import { render } from "@solidjs/web";
import { afterEach, expect, it, vi } from "vite-plus/test";
import { createAPI, type API, type Schema } from "../../api";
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
const api = {
  ...createAPI("/api"),
  download: vi.fn<API["download"]>(async () => ({
    type: "file",
    file: savedFile,
    downloadUrl: "/file",
  })),
  openResource: vi.fn<API["openResource"]>(async () => {}),
  googleDrive: {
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
    () => <ResourceRow api={api} materialId="SRY1" resource={resource} reload={reload} />,
    document.body,
  );
  for (const menu of document.querySelectorAll<HTMLElement>("[popover]")) {
    Object.defineProperty(menu, "hidePopover", { value: vi.fn() });
  }
}
function click(label: string) {
  const button = [...document.querySelectorAll("button")].find((b) =>
    b.textContent?.includes(label),
  );
  expect(button).toBeDefined();
  button!.click();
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

it("opens Google Drive folders externally without using file download APIs", async () => {
  const url = "https://drive.google.com/drive/folders/child";
  mount({ ...base, url, googleDrive: { kind: "folder", id: "child" } });
  click("Handout");
  await vi.waitFor(() => expect(openExternal).toHaveBeenCalledWith(url));
  expect(api.googleDrive.download).not.toHaveBeenCalled();
  expect(api.googleDrive.openFile).not.toHaveBeenCalled();
  expect(api.download).not.toHaveBeenCalled();
  expect(document.body.textContent).not.toContain("再ダウンロード");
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
