// @vitest-environment jsdom
import { render } from "@solidjs/web";
import { afterEach, expect, it } from "vite-plus/test";
import MaterialIcon from "./MaterialIcon";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.replaceChildren();
});

it.each([
  ["material", "folder-closed", "資料"],
  ["report", "file-pen-line", "レポート"],
  ["test", "list-checks", "テスト"],
  ["questionnaire", "clipboard-check", "アンケート"],
  ["e-learning", "monitor-play", "eラーニング"],
  ["board", "messages-square", "掲示板"],
  ["feedback", "message-square-reply", "フィードバック"],
  ["unknown", "circle-question-mark", "不明"],
] as const)("uses %s icon %s with label %s", (type, icon, label) => {
  dispose = render(() => <MaterialIcon type={type} />, document.body);
  const description = document.querySelector(".material-icon")!;
  expect(description.getAttribute("title")).toBe(label);
  expect(description.getAttribute("aria-label")).toBe(label);
  expect(document.querySelectorAll(".material-icon > svg")).toHaveLength(1);
  expect(document.querySelector(`.lucide-${icon}`)?.getAttribute("aria-hidden")).toBe("true");
});

it.each([
  ["material", "folder-open"],
  ["report", "file-pen-line"],
] as const)("uses an open folder only for material collections: %s", (type, icon) => {
  dispose = render(() => <MaterialIcon type={type} open />, document.body);
  expect(document.querySelectorAll(".material-icon > svg")).toHaveLength(1);
  expect(document.querySelector(`.lucide-${icon}`)?.getAttribute("aria-hidden")).toBe("true");
  expect(document.querySelector(".lucide-folder-closed")).toBeNull();
});
