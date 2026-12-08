// @vitest-environment jsdom
import { render } from "@solidjs/web";
import { createSignal, flush } from "solid-js";
import { afterEach, expect, it } from "vite-plus/test";
import type { Status } from "../api";
import Progress from "./Progress";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.replaceChildren();
});

it("keeps its feedback slot and live region mounted across pending changes", () => {
  const [pending, setPending] = createSignal(false);
  dispose = render(() => <Progress pending={pending()} error="" />, document.body);
  const feedback = document.querySelector(".operation-feedback");
  const status = document.querySelector('[role="status"]');
  expect(feedback).not.toBeNull();
  expect(status?.textContent).toBe("");
  expect(status?.getAttribute("aria-live")).toBe("polite");
  expect(status?.getAttribute("aria-atomic")).toBe("true");

  setPending(true);
  flush();
  expect(status?.textContent).toBe("読み込み中");
  expect(document.querySelector(".operation-progress")).not.toBeNull();

  setPending(false);
  flush();
  expect(document.querySelector(".operation-feedback")).toBe(feedback);
  expect(document.querySelector('[role="status"]')).toBe(status);
  expect(status?.textContent).toBe("");
  expect(document.querySelector(".operation-progress")).toBeNull();
  expect(document.querySelector('[role="alert"]')).toBeNull();
});

it.each([0, 12])("shows counts only for a known total of %s", (total) => {
  const status: Status = {
    attempt: 1,
    status: "running",
    progress: { stage: "fetching-materials", completed: 3, total },
  };
  dispose = render(() => <Progress pending={true} error="" status={status} />, document.body);
  expect(document.querySelector(".tnum")?.textContent ?? "").toBe(total ? "3 / 12" : "");
  expect(document.querySelector(".operation-progress > span")?.textContent).toBe("教材を取得中");
});

it("announces errors separately from progress and clears recovered errors", () => {
  const [error, setError] = createSignal("取得に失敗しました。");
  dispose = render(() => <Progress pending={true} error={error()} />, document.body);
  expect(document.querySelector('[role="alert"]')?.textContent).toBe(error());
  expect(document.querySelector('[role="status"]')?.textContent).toBe("読み込み中");

  setError("");
  flush();
  expect(document.querySelector('[role="alert"]')).toBeNull();
  expect(document.querySelector('[role="status"]')?.textContent).toBe("読み込み中");
});
