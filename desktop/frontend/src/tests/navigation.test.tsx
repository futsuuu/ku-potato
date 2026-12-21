// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vite-plus/test";
import { render } from "@solidjs/web";
import { flush } from "solid-js";
import { createRouter, hashHistory } from "@solidjs/router";
import { fileRoutes } from "@solidjs/router/fs";
import { pageRoutes } from "virtual:file-routes";
import { createAPI, type API, type Schema } from "../api";
import { WorkspaceProvider } from "../workspace";
import Layout from "../components/Layout";

const course: Schema["Course"] = {
  name: "情報科学",
  lmsCourseId: "C 1",
  academicYear: 2026,
  type: "other",
  availability: "available",
};
const material: Schema["Material"] = {
  name: "講義資料",
  lmsMaterialId: "M 1",
  type: "material",
  resourceAvailability: "available",
  status: "unknown",
  publicationDeadlineKind: "unlisted",
  materialLinkAvailable: true,
};
const reportMaterial: Schema["Material"] = {
  ...material,
  lmsMaterialId: "R 1",
  name: "第1回レポート",
  type: "report",
  status: "unsubmitted",
};
const report: Schema["Report"] = {
  status: "unsubmitted",
  submissionPeriodKind: "unlisted",
  correctionMode: "unknown",
  promptHtml: "<p>講義の内容をまとめてください。</p>",
};
const testMaterial: Schema["Material"] = {
  ...material,
  lmsMaterialId: "TST1",
  name: "確認テスト",
  type: "test",
  status: "completed",
};
const questionnaireMaterial: Schema["Material"] = {
  ...material,
  lmsMaterialId: "QUE1",
  name: "講義アンケート",
  type: "questionnaire",
  status: "unanswered",
};
const testOverview: Schema["TestOverview"] = {
  status: "completed",
  maximumScore: 12.5,
  remainingAttempts: 0,
  closesAt: "2026-10-10T03:00:00Z",
  submissionDueAt: "2026-10-10T04:00:00Z",
  precautions: "時間内に提出してください。",
};
const questionnaire: Schema["Questionnaire"] = {
  status: "unanswered",
  anonymous: false,
  correctionMode: "limited",
  correctionLimit: 0,
  retrievedAt: "2026-10-01T01:00:00Z",
  questions: [
    {
      prompt: "どの教室ですか",
      description: "ひとつ選んでください。",
      required: true,
      kind: "single-choice",
      choices: ["西", "東", "西"],
    },
    {
      prompt: "感想はありますか",
      required: false,
      kind: "free-response",
      choices: [],
    },
  ],
};
const assignment: Schema["Assignment"] = {
  lmsCourseId: "C 1",
  folderName: "第1回",
  material: {
    ...reportMaterial,
    publicationDeadlineKind: "at",
    publicationDeadlineAt: "2099-12-20T14:59:00Z",
  },
};
const baseAPI = createAPI("http://localhost");
const api = {
  ...baseAPI,
  download: vi.fn<API["download"]>(),
  openResource: vi.fn<API["openResource"]>(),
  googleDrive: {
    ...baseAPI.googleDrive,
    listFolder: vi.fn<API["googleDrive"]["listFolder"]>(),
  },
  auth: vi.fn(async () => ({ status: "unauthenticated" as const })),
  webauthn: vi.fn(async () => ({ registered: false })),
  google: {
    ...baseAPI.google,
    auth: vi.fn(async () => ({ status: "authenticated" as const })),
    login: vi.fn<API["google"]["login"]>(async () => ({ status: "authenticated" })),
    check: vi.fn<API["google"]["check"]>(async () => ({ status: "unauthenticated" })),
  },
  courses: vi.fn<API["courses"]>(async () => [course]),
  assignments: vi.fn<API["assignments"]>(async () => ({ assignments: [], failures: [] })),
  materials: vi.fn<API["materials"]>(async () => ({
    lmsCourseId: "C 1",
    folders: [
      {
        name: "第1回",
        descriptionHtml:
          '<p>今週の教材です。</p><a href="https://example.com/guide">案内</a><script>alert(1)</script>',
        materials: [material, reportMaterial, testMaterial, questionnaireMaterial],
      },
    ],
  })),
  detail: vi.fn<API["detail"]>(async (id) => {
    const detail = { course, resources: [], contentArchived: false };
    switch (id) {
      case reportMaterial.lmsMaterialId:
        return { ...detail, material: reportMaterial, report };
      case testMaterial.lmsMaterialId:
        return { ...detail, material: testMaterial, testOverview };
      case questionnaireMaterial.lmsMaterialId:
        return { ...detail, material: questionnaireMaterial, questionnaire };
      default:
        return { ...detail, material };
    }
  }),
};
let dispose: (() => void) | undefined;

beforeEach(() => {
  vi.resetAllMocks();
  vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("Unexpected network request")));
  vi.spyOn(window, "scrollTo").mockImplementation(() => {});
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.replaceChildren();
  expect(fetch).not.toHaveBeenCalled();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function mount(path: string, native = false) {
  window.history.replaceState(null, "", native ? `/#${path}` : path);
  const host = document.createElement("div");
  document.body.append(host);
  const Router = createRouter({
    routes: fileRoutes(pageRoutes),
    history: native ? hashHistory() : undefined,
    scrollRestoration: false,
  });
  dispose = render(
    () => (
      <WorkspaceProvider api={api}>
        <Router>{(props) => <Layout>{props.children}</Layout>}</Router>
      </WorkspaceProvider>
    ),
    host,
  );
}

async function title(expected: string) {
  await vi.waitFor(() => expect(document.querySelector("h1")?.textContent).toBe(expected), {
    timeout: 10000,
  });
}

it("keeps Google and LMS authentication independent across route changes", async () => {
  mount("/");
  await title("講義一覧");
  const google = document.querySelector('section[aria-label="Google（@g.kogakuin.jp）"]');
  const lms = document.querySelector('section[aria-label="統合認証システム"]');
  const panel = document.querySelector(".authentication-panel");
  expect(document.querySelectorAll(".authentication-panel")).toHaveLength(1);
  expect(panel?.getAttribute("tabindex")).toBe("0");
  expect(panel?.getAttribute("aria-label")).toBe("認証");
  expect(google?.parentElement).toBe(panel);
  expect(lms?.parentElement).toBe(panel);
  await vi.waitFor(() =>
    expect(google?.querySelector(".authentication-state")?.getAttribute("aria-label")).toBe(
      "ログイン済み",
    ),
  );
  expect(lms?.querySelector(".authentication-title")?.textContent).toBe("統合認証システム");
  expect(lms?.querySelector(".authentication-state")?.getAttribute("aria-label")).toBe(
    "未ログイン",
  );
  const check = google?.querySelector<HTMLButtonElement>('button[title="認証状態を確認"]');
  expect(check?.textContent).toBe("認証状態を確認");
  check?.click();
  await vi.waitFor(() =>
    expect(google?.querySelector(".authentication-state")?.getAttribute("aria-label")).toBe(
      "未ログイン",
    ),
  );
  expect(google?.querySelector(".app-button")?.textContent).toBe("ブラウザでログイン");
  expect(api.google.check).toHaveBeenCalledOnce();
  expect(lms?.querySelector(".authentication-state")?.getAttribute("aria-label")).toBe(
    "未ログイン",
  );
  document.querySelector<HTMLAnchorElement>('nav a[href="/assignments"]')?.click();
  await title("期限前の課題");
  expect(
    document
      .querySelector('section[aria-label="Google（@g.kogakuin.jp）"] .authentication-state')
      ?.getAttribute("aria-label"),
  ).toBe("未ログイン");
  expect(api.google.auth).toHaveBeenCalledOnce();
  expect(api.auth).toHaveBeenCalledOnce();
}, 15000);

it("allows Google browser login after a successful check without affecting LMS authentication", async () => {
  api.google.check.mockResolvedValueOnce({ status: "authenticated" });
  mount("/");
  await title("講義一覧");
  const google = document.querySelector('section[aria-label="Google（@g.kogakuin.jp）"]')!;
  const lms = document.querySelector('section[aria-label="統合認証システム"]')!;
  const check = google.querySelector<HTMLButtonElement>(".authentication-action-button")!;
  const login = google.querySelector<HTMLButtonElement>(".authentication-login-button")!;
  await vi.waitFor(() => expect(login.disabled).toBe(false));
  expect(login.textContent).toBe("ブラウザでログイン");
  expect(google.querySelector('[role="alert"]')).toBeNull();
  check.click();
  flush();
  await vi.waitFor(() => {
    expect(check.disabled).toBe(false);
    expect(login.disabled).toBe(false);
  });
  expect(api.google.check).toHaveBeenCalledOnce();
  expect(api.google.login).not.toHaveBeenCalled();
  expect(google.querySelector(".authentication-state")?.getAttribute("data-status")).toBe(
    "authenticated",
  );
  expect(google.querySelector(".authentication-login-button")).toBe(login);
  expect(login.disabled).toBe(false);
  login.click();
  flush();
  await vi.waitFor(() => expect(login.disabled).toBe(false));
  expect(api.google.login).toHaveBeenCalledOnce();
  expect(google.querySelector(".authentication-state")?.getAttribute("data-status")).toBe(
    "authenticated",
  );
  expect(lms.querySelector(".authentication-state")?.getAttribute("data-status")).toBe(
    "unauthenticated",
  );
  expect(api.courses).toHaveBeenCalledOnce();
  expect(api.auth).toHaveBeenCalledOnce();
  expect(api.google.auth).toHaveBeenCalledOnce();
});

function click(selector: string) {
  const link = document.querySelector<HTMLAnchorElement>(selector);
  expect(link).not.toBeNull();
  // Click the row's metadata, outside the title, to exercise its full link area.
  (link?.querySelector<HTMLElement>("small") ?? link)?.click();
}

it("navigates full course/material links and restores browser back/forward", async () => {
  mount("/");
  await title("講義一覧");
  await vi.waitFor(() => expect(document.querySelector(".grouped-list .item-link")).not.toBeNull());
  document.querySelector(".page-content")!.scrollTop = 200;
  click(".item-link");
  await title(course.name);
  expect(document.querySelector(".page-content")?.scrollTop).toBe(0);
  expect(document.querySelector('nav[aria-label="パンくずリスト"] a[href="/"]')?.textContent).toBe(
    "講義一覧",
  );
  expect(window.location.pathname).toBe("/courses/C%201");
  await vi.waitFor(() => expect(document.querySelector("a.item-link")).not.toBeNull());
  expect(document.querySelector("a.item-link .lucide-folder-closed")).not.toBeNull();
  expect(document.querySelector("a.item-link .lucide-folder-open")).toBeNull();
  click("a.item-link");
  await title(material.name);
  expect(document.querySelector(".page-header .lucide-folder-open")).not.toBeNull();
  expect(document.querySelector(".page-header .lucide-folder-closed")).toBeNull();
  expect(api.detail).toHaveBeenCalledWith("M 1", "auto", expect.anything());
  document.querySelector(".page-content")!.scrollTop = 200;
  window.history.back();
  await title(course.name);
  expect(document.querySelector(".page-content")?.scrollTop).toBe(0);
  document.querySelector(".page-content")!.scrollTop = 200;
  window.history.forward();
  await title(material.name);
  expect(document.querySelector(".page-content")?.scrollTop).toBe(0);
}, 15000);

it("shows a sanitized folder description beneath its name", async () => {
  mount("/courses/C%201");
  await title(course.name);
  await vi.waitFor(() => expect(document.querySelector(".folder-description")).not.toBeNull());
  const heading = document.querySelector(".grouped-list > div")!;
  expect(heading.querySelector("h3")?.textContent).toBe("第1回");
  expect(heading.querySelector(".folder-description")?.textContent).toBe("今週の教材です。案内");
  expect(heading.querySelector(".folder-description script")).toBeNull();
});

it("loads a deep link from URL parameters without a previous selection", async () => {
  mount("/courses/C%201/materials/M%201");
  await title(material.name);
  expect(api.detail).toHaveBeenCalledWith("M 1", "auto", expect.anything());
  expect(
    [...document.querySelectorAll('nav[aria-label="パンくずリスト"] a')].map((link) => [
      link.textContent,
      link.getAttribute("href"),
    ]),
  ).toEqual([
    ["講義一覧", "/"],
    [course.name, "/courses/C%201"],
  ]);
  expect(
    document.querySelector('nav[aria-label="パンくずリスト"] [aria-current="page"]')?.textContent,
  ).toBe(material.name);
  expect(document.querySelector(".page-content")?.textContent).not.toContain("へ戻る");
  click('nav[aria-label="パンくずリスト"] a[href="/courses/C%201"]');
  await title(course.name);
  expect(api.materials).toHaveBeenCalledWith("C 1", "auto", expect.anything());
  click('nav[aria-label="パンくずリスト"] a[href="/"]');
  await title("講義一覧");
});

it("preserves an expanded Drive folder and its pending child listing after a sibling download", async () => {
  const folder = {
    lmsResourceId: "SRS1",
    name: "Drive folder",
    type: "external",
    status: "unknown",
    url: "https://drive.google.com/drive/folders/root",
    googleDrive: { kind: "folder", id: "root" },
  } satisfies Schema["Resource"];
  const sibling = {
    lmsResourceId: "SRS2",
    name: "LMS handout.pdf",
    type: "file",
    status: "unviewed",
  } satisfies Schema["Resource"];
  const child = {
    id: "child",
    kind: "folder",
    name: "Drive subfolder",
    observedInLatestRetrieval: true,
    url: "https://drive.google.com/drive/folders/child",
  } satisfies Schema["GoogleDriveFolderEntry"];
  const nestedFile = {
    id: "nested_file",
    kind: "file",
    name: "Nested file.pdf",
    observedInLatestRetrieval: true,
    url: "https://drive.google.com/file/d/nested_file/view",
  } satisfies Schema["GoogleDriveFolderEntry"];
  const file = { contentHash: "a".repeat(64), originalFilename: sibling.name, originalSize: 3 };
  const listing = { completeness: "unknown", retrievedAt: "2026-04-01T00:00:00Z" } as const;
  const updatedName = "Drive folder (updated)";
  api.detail.mockResolvedValueOnce({
    course,
    material,
    resources: [folder, sibling],
    contentArchived: false,
  });
  api.detail.mockResolvedValueOnce({
    course,
    material,
    contentArchived: false,
    resources: [
      { ...sibling, status: "viewed", savedFile: file },
      { ...folder, name: updatedName },
    ],
  });
  api.download.mockResolvedValueOnce({ type: "file", file, downloadUrl: "/file" });
  api.openResource.mockResolvedValueOnce(undefined);
  let finishListing!: () => void;
  api.googleDrive.listFolder
    .mockResolvedValueOnce({ ...listing, folderId: folder.googleDrive.id, entries: [child] })
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finishListing = () => resolve({ ...listing, folderId: child.id, entries: [nestedFile] });
        }),
    );

  const button = (name: string) =>
    [...document.querySelectorAll<HTMLButtonElement>(".resource-main")].find(
      (button) => button.textContent === name,
    );
  mount("/courses/C%201/materials/M%201");
  await vi.waitFor(() => expect(button(folder.name)).toBeDefined());
  const parentButton = button(folder.name)!;
  parentButton.click();
  await vi.waitFor(() => expect(button(child.name)).toBeDefined());
  const childButton = button(child.name)!;
  childButton.click();
  await vi.waitFor(() => expect(api.googleDrive.listFolder).toHaveBeenCalledTimes(2));
  const childSignal = api.googleDrive.listFolder.mock.calls[1][2]?.signal;

  button(sibling.name)!.click();
  await vi.waitFor(() => expect(button(updatedName)).toBeDefined());
  expect(api.download).toHaveBeenCalledExactlyOnceWith(
    "M 1",
    sibling.lmsResourceId,
    expect.anything(),
  );
  expect(api.detail).toHaveBeenLastCalledWith("M 1", "false", expect.anything());
  expect(button(updatedName)).toBe(parentButton);
  expect(button(child.name)).toBe(childButton);
  expect(parentButton.getAttribute("aria-expanded")).toBe("true");
  expect(childButton.getAttribute("aria-expanded")).toBe("true");
  expect(childSignal?.aborted).toBe(false);

  finishListing();
  await vi.waitFor(() => expect(button(nestedFile.name)).toBeDefined());
  expect(api.googleDrive.listFolder).toHaveBeenCalledTimes(2);
});

it("uses the fetched course name in breadcrumbs when the course list is empty", async () => {
  api.courses.mockResolvedValueOnce([]);
  mount("/courses/C%201/materials/M%201");
  await title(material.name);
  expect(
    document.querySelector('nav[aria-label="パンくずリスト"] a[href="/courses/C%201"]')
      ?.textContent,
  ).toBe(course.name);
});

it("opens a report from the course list and displays its prompt", async () => {
  mount("/courses/C%201");
  await title(course.name);
  const selector = 'a.item-link[href="/courses/C%201/materials/R%201"]';
  await vi.waitFor(() => expect(document.querySelector(selector)).not.toBeNull());
  click(selector);
  await title(reportMaterial.name);
  expect(api.detail).toHaveBeenCalledWith("R 1", "auto", expect.anything());
  expect(document.querySelector(".report-content")?.textContent).toBe(
    "講義の内容をまとめてください。",
  );
  const syncButton = document.querySelector<HTMLButtonElement>(".page-header button");
  expect(syncButton?.getAttribute("aria-label")).toBe("レポートを同期");
  expect(syncButton?.title).toBe("レポートを同期");
  expect(syncButton?.textContent).toBe("");
  await vi.waitFor(() => expect(syncButton?.disabled).toBe(false));
  syncButton?.click();
  await vi.waitFor(() =>
    expect(api.detail).toHaveBeenLastCalledWith("R 1", "true", expect.anything()),
  );
  expect(document.querySelector("h2")?.textContent).toBe("課題内容");
});

it("opens a test overview from the course list and separates the two deadlines", async () => {
  mount("/courses/C%201");
  const selector = 'a.item-link[href="/courses/C%201/materials/TST1"]';
  await vi.waitFor(() => expect(document.querySelector(selector)).not.toBeNull());
  click(selector);
  await title(testMaterial.name);
  expect(document.querySelector("h2")?.textContent).toBe("テスト概要");
  const facts = new Map(
    [...document.querySelectorAll(".material-detail-facts dt")].map((label) => [
      label.textContent,
      label.nextElementSibling?.textContent,
    ]),
  );
  expect(facts.get("公開終了")).toContain("12:00");
  expect(facts.get("提出期限")).toContain("13:00");
  expect(facts.get("残りの実施回数")).toBe("0回");
  expect(facts.get("今回の実施回次")).toBe("不明");
  expect(document.querySelector(".material-detail-text")?.textContent).toBe(
    testOverview.precautions,
  );
  const sync = document.querySelector<HTMLButtonElement>('button[aria-label="テストを同期"]');
  await vi.waitFor(() => expect(sync?.disabled).toBe(false));
  sync?.click();
  await vi.waitFor(() =>
    expect(api.detail).toHaveBeenLastCalledWith("TST1", "true", expect.anything()),
  );
});

it.each([testMaterial, questionnaireMaterial])(
  "keeps $name visible when first-time detail synchronization fails",
  async (material) => {
    let failSync!: (error: Error) => void;
    const syncResult = new Promise<never>((_resolve, reject) => {
      failSync = reject;
    });
    api.detail.mockImplementationOnce((_id, _sync, observe) => {
      observe?.onPreview?.({ course, material, resources: [], contentArchived: false });
      return syncResult;
    });
    mount(`/courses/C%201/materials/${material.lmsMaterialId}`);

    await title(material.name);
    expect(api.detail).toHaveBeenCalledExactlyOnceWith(
      material.lmsMaterialId,
      "auto",
      expect.anything(),
    );
    expect(document.querySelector(".page-content")?.textContent).toContain("期限なし");
    expect(document.querySelector(".operation-progress")).not.toBeNull();

    failSync(new Error("認証が必要です。"));
    await vi.waitFor(() =>
      expect(document.querySelector(".error-message")?.textContent).toBe("認証が必要です。"),
    );
    await title(material.name);
    expect(document.querySelector(".page-content")?.textContent).toContain("期限なし");
  },
);

it("does not force synchronization when auto returns a listing without detail", async () => {
  api.detail.mockResolvedValueOnce({
    course,
    material: testMaterial,
    resources: [],
    contentArchived: false,
  });
  mount("/courses/C%201/materials/TST1");
  await title(testMaterial.name);
  expect(api.detail).toHaveBeenCalledExactlyOnceWith("TST1", "auto", expect.anything());
  expect(document.querySelector(".no-content")?.textContent).toBe(
    "テストの概要が取得されていません。",
  );
});

it("distinguishes the updated listing from a test overview retained after synchronization", async () => {
  const retrievedAt = "2026-10-01T01:00:00Z";
  const oldDetail = {
    course,
    material: { ...testMaterial, status: "not-started" as const },
    resources: [],
    contentArchived: false,
    testOverview: {
      ...testOverview,
      status: "not-started" as const,
      remainingAttempts: 4,
      retrievedAt,
    },
  };
  api.detail.mockResolvedValueOnce(oldDetail).mockResolvedValueOnce({
    ...oldDetail,
    material: { ...testMaterial, materialLinkAvailable: false },
    contentArchived: true,
  });
  mount("/courses/C%201/materials/TST1");
  await title(testMaterial.name);
  expect(document.querySelector(".material-detail-section")?.textContent).toContain(
    "詳細の取得日時",
  );
  click('button[aria-label="テストを同期"]');
  await vi.waitFor(() =>
    expect(document.querySelector(".page-content")?.textContent).toContain(
      "教材一覧での状況: 実施済み",
    ),
  );

  const section = document.querySelector(".material-detail-section");
  expect(section?.textContent).toContain("過去の取得データ");
  expect(section?.querySelector("time")?.dateTime).toBe(retrievedAt);
  expect(section?.textContent).toContain("未実施");
  expect(section?.textContent).toContain("4回");
});

it("opens a questionnaire from upcoming assignments and displays ordered read-only questions", async () => {
  api.assignments.mockResolvedValueOnce({
    assignments: [
      {
        ...assignment,
        material: {
          ...questionnaireMaterial,
          publicationDeadlineKind: "at",
          publicationDeadlineAt: "2099-12-20T14:59:00Z",
        },
      },
    ],
    failures: [],
  });
  mount("/assignments");
  const selector = 'a.item-link[href="/courses/C%201/materials/QUE1"]';
  await vi.waitFor(() => expect(document.querySelector(selector)).not.toBeNull());
  click(selector);
  await title(questionnaireMaterial.name);
  const content = document.querySelector(".material-detail-section")!;
  expect(content.textContent).toContain("記名");
  expect(content.textContent).toContain("0回まで");
  expect(content.textContent).toContain("単一選択・必須");
  expect(content.textContent).toContain("ひとつ選んでください。");
  expect(
    [...content.querySelectorAll("ol > li > p:first-child")].map((node) => node.textContent),
  ).toEqual(["どの教室ですか", "感想はありますか"]);
  expect([...content.querySelectorAll("ol ul li")].map((node) => node.textContent)).toEqual([
    "西",
    "東",
    "西",
  ]);
  expect(content.querySelector("input, textarea, button")).toBeNull();
  expect(content.textContent).not.toContain("過去の取得データ");
});

it.each([false, true])(
  "distinguishes an empty questionnaire snapshot from no snapshot (%s)",
  async (retrieved) => {
    api.detail.mockResolvedValueOnce({
      course,
      material: { ...questionnaireMaterial, archived: true },
      resources: [],
      questionnaire: retrieved ? { ...questionnaire, questions: [] } : undefined,
      contentArchived: retrieved,
    });
    mount("/courses/C%201/materials/QUE1");
    await title(questionnaireMaterial.name);
    expect(document.querySelector(".no-content")?.textContent).toBe(
      retrieved
        ? "取得した詳細に設問はありません。"
        : "過去に取得したアンケートの詳細はありません。",
    );
    expect(document.querySelector(".page-content")?.textContent?.includes("過去の取得データ")).toBe(
      retrieved,
    );
  },
);

it("keeps Wails navigation on the root document with hash history", async () => {
  mount("/courses/C%201/materials/M%201", true);
  await title(material.name);
  click('nav[aria-label="パンくずリスト"] a[href="/courses/C%201"]');
  await title(course.name);
  expect(window.location.pathname).toBe("/");
  expect(window.location.hash).toBe("#/courses/C%201");
  click('nav[aria-label="パンくずリスト"] a[href="/"]');
  await title("講義一覧");
  expect(window.location.pathname).toBe("/");
  expect(window.location.hash).toBe("#/");
});

it("routes assignments and unknown URLs through filesystem routes", async () => {
  mount("/assignments");
  await title("期限前の課題");
  expect(api.assignments).toHaveBeenCalled();
  expect(
    document.querySelector('nav[aria-label="パンくずリスト"] [aria-current="page"]')?.textContent,
  ).toBe("期限前の課題");
  dispose?.();
  mount("/missing/page");
  await title("ページが見つかりません");
  expect(document.querySelector(".page-content")?.textContent).not.toContain("へ戻る");
  click('nav[aria-label="パンくずリスト"] a[href="/"]');
  await title("講義一覧");
});

const pages = [
  { path: "/", request: api.courses, loading: "講義を読み込んでいます。" },
  { path: "/courses/C%201", request: api.materials, loading: "教材を読み込んでいます。" },
  { path: "/assignments", request: api.assignments, loading: "課題を読み込んでいます。" },
  {
    path: "/courses/C%201/materials/M%201",
    request: api.detail,
    loading: "資料を読み込んでいます。",
  },
];

it.each(pages)("displays loading state at $path", async ({ path, request, loading }) => {
  request.mockReturnValueOnce(new Promise<never>(() => {}));
  mount(path);
  await vi.waitFor(() => expect(document.querySelector(".no-content")?.textContent).toBe(loading));
  expect(document.querySelector('.page-content [role="status"]')).not.toBeNull();
  expect(document.querySelector<HTMLButtonElement>(".page-header button")?.disabled).toBe(true);
});

it.each(pages)("displays request failures at $path", async ({ path, request }) => {
  request.mockRejectedValueOnce(new Error("取得に失敗しました。"));
  mount(path);
  await vi.waitFor(() =>
    expect(document.querySelector('.page-content [role="alert"]')?.textContent).toContain(
      "取得に失敗しました。",
    ),
  );
  expect(document.querySelector<HTMLButtonElement>(".page-header button")?.disabled).toBe(false);
});

it.each([
  {
    path: "/",
    prepare: () => api.courses.mockResolvedValueOnce([]),
    expected: "講義がありません。",
  },
  {
    path: "/courses/C%201",
    prepare: () => api.materials.mockResolvedValueOnce({ lmsCourseId: "C 1", folders: [] }),
    expected: "教材がありません。",
  },
  {
    path: "/assignments",
    prepare: () => api.assignments.mockResolvedValueOnce({ assignments: [], failures: [] }),
    expected: "期限前の課題はありません。",
  },
  {
    path: "/courses/C%201/materials/M%201",
    prepare: () =>
      api.detail.mockResolvedValueOnce({ course, material, resources: [], contentArchived: false }),
    expected: "資料がありません。",
  },
])("displays empty state at $path", async ({ path, prepare, expected }) => {
  prepare();
  mount(path);
  await vi.waitFor(() => expect(document.querySelector(".no-content")?.textContent).toBe(expected));
  expect(document.querySelector('.page-content [role="status"]')?.textContent).toBe("");
});

it("distinguishes empty folders from missing materials", async () => {
  api.materials.mockResolvedValueOnce({
    lmsCourseId: "C 1",
    folders: [{ name: "公開前の教材", materials: [] }],
  });
  mount("/courses/C%201");
  await vi.waitFor(() =>
    expect(document.querySelector(".folder-empty")?.textContent).toBe(
      "このフォルダに教材はありません。",
    ),
  );
  expect(document.querySelector("h3")?.textContent).toBe("公開前の教材");
  expect(document.querySelector(".no-content")).toBeNull();
});

it("distinguishes unfetched archived resources from empty published materials", async () => {
  api.detail.mockResolvedValueOnce({
    course,
    material: { ...material, archived: true },
    resources: [],
    contentArchived: false,
  });
  mount("/courses/C%201/materials/M%201");
  await vi.waitFor(() =>
    expect(document.querySelector(".no-content")?.textContent).toBe(
      "過去に取得した資料データがありません。",
    ),
  );
});

it.each([false, true])("explains missing report content with archived=%s", async (archived) => {
  api.detail.mockResolvedValueOnce({
    course,
    material: { ...reportMaterial, archived },
    resources: [],
    contentArchived: false,
  });
  mount("/courses/C%201/materials/R%201");
  await title(reportMaterial.name);
  expect(document.querySelector(".no-content")?.textContent).toBe(
    archived
      ? "過去に取得したレポートの内容はありません。"
      : "レポートの内容が取得されていません。",
  );
});

it.each([false, true])(
  "shows course failures alongside assignments: %s",
  async (hasAssignments) => {
    api.assignments.mockResolvedValueOnce({
      assignments: hasAssignments ? [assignment] : [],
      failures: [
        {
          lmsCourseId: "C 1",
          error: { reason: "authentication-required", message: "認証が必要です。" },
        },
      ],
    });
    mount("/assignments");
    await vi.waitFor(() =>
      expect(document.querySelector('.page-content [role="alert"]')?.textContent).toBe(
        `${course.name}: 認証が必要です。`,
      ),
    );
    if (hasAssignments) {
      expect(document.querySelector("a.item-link")?.textContent).toContain(reportMaterial.name);
      expect(document.querySelector(".no-content")).toBeNull();
    } else {
      expect(document.querySelector(".no-content")?.textContent).toBe("期限前の課題はありません。");
    }
  },
);

it("opens report details from upcoming assignments", async () => {
  api.assignments.mockResolvedValueOnce({ assignments: [assignment], failures: [] });
  mount("/assignments");
  await vi.waitFor(() => expect(document.querySelector("a.item-link")).not.toBeNull());
  click("a.item-link");
  await title(reportMaterial.name);
  expect(api.detail).toHaveBeenCalledWith("R 1", "auto", expect.anything());
  expect(document.querySelector(".report-content")?.textContent).toBe(
    "講義の内容をまとめてください。",
  );
});

it.each([
  ["pending", "講義を取得中"],
  ["failed", "同期に失敗しました。"],
] as const)("keeps saved courses visible when syncing is %s", async (outcome, expected) => {
  api.courses.mockResolvedValueOnce([course]);
  if (outcome === "pending") {
    api.courses.mockImplementationOnce((_sync, observe) => {
      observe?.onStatus?.({
        attempt: 1,
        status: "running",
        progress: { stage: "fetching-courses", completed: 0, total: 1 },
      });
      return new Promise(() => {});
    });
  } else {
    api.courses.mockRejectedValueOnce(new Error("同期に失敗しました。"));
  }
  mount("/");
  await vi.waitFor(() => expect(document.querySelector(".item-link")).not.toBeNull());
  const sync = document.querySelector<HTMLButtonElement>(".page-header button")!;
  await vi.waitFor(() => expect(sync.disabled).toBe(false));
  sync.click();
  await vi.waitFor(() =>
    expect(document.querySelector(".page-content")?.textContent).toContain(expected),
  );
  expect(document.querySelector(".item-link")?.textContent).toContain(course.name);
  expect(api.courses).toHaveBeenLastCalledWith("true", expect.anything());
  expect(sync.disabled).toBe(outcome === "pending");
});
