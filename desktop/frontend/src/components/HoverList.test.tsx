// @vitest-environment jsdom
import { render } from "@solidjs/web";
import { flush } from "solid-js";
import { afterEach, expect, it, vi } from "vite-plus/test";
import HoverList from "./HoverList";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.replaceChildren();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function mount() {
  dispose = render(
    () => (
      <HoverList>
        <a class="linked-item" href="/first">
          <span>First</span>
        </a>
        <a class="linked-item" href="/second">
          <span>Second</span>
        </a>
        <a class="linked-item" href="/disabled" aria-disabled="true">
          Disabled
        </a>
        <div class="item-link">Unavailable</div>
        <ul>
          <li class="resource-row">
            <button class="resource-main">
              <span>Open</span>
            </button>
            <button class="resource-action">Download</button>
          </li>
          <li class="resource-row">
            <button class="resource-main" disabled>
              Unavailable resource
            </button>
          </li>
          <li class="resource-row">
            <div class="resource-heading">
              <button class="resource-main" aria-expanded="true">
                Folder
              </button>
            </div>
            <ul>
              <li class="resource-row">
                <button class="resource-main">Nested resource</button>
              </li>
            </ul>
          </li>
        </ul>
      </HoverList>
    ),
    document.body,
  );
  flush();
  const root = document.querySelector<HTMLElement>(".hover-list")!;
  const links = root.querySelectorAll<HTMLAnchorElement>("a");
  vi.spyOn(root, "getBoundingClientRect").mockReturnValue(new DOMRect(100, 200, 500, 400));
  vi.spyOn(links[0]!, "getBoundingClientRect").mockReturnValue(new DOMRect(120, 210, 400, 60));
  vi.spyOn(links[1]!, "getBoundingClientRect").mockReturnValue(new DOMRect(130, 270, 350, 100));
  return { root, first: links[0]!, second: links[1]!, disabled: links[2]! };
}

function hover(target: Element, relatedTarget: EventTarget | null = null, pointerType = "mouse") {
  const event = new MouseEvent("pointerover", { bubbles: true, relatedTarget });
  Object.defineProperty(event, "pointerType", { value: pointerType });
  target.dispatchEvent(event);
}

it("places the first highlight immediately and animates between links", () => {
  const { root, first, second } = mount();
  hover(first.querySelector("span")!);
  expect(root.style.getPropertyValue("--hover-x")).toBe("20px");
  expect(root.style.getPropertyValue("--hover-y")).toBe("10px");
  expect(root.style.getPropertyValue("--hover-width")).toBe("400px");
  expect(root.style.getPropertyValue("--hover-height")).toBe("60px");
  expect(root.style.getPropertyValue("--hover-duration")).toBe("0s");

  hover(second.querySelector("span")!, first);
  expect(root.style.getPropertyValue("--hover-x")).toBe("30px");
  expect(root.style.getPropertyValue("--hover-y")).toBe("70px");
  expect(root.style.getPropertyValue("--hover-width")).toBe("350px");
  expect(root.style.getPropertyValue("--hover-height")).toBe("100px");
  expect(root.style.getPropertyValue("--hover-duration")).toBe("50ms");
  hover(second, second.querySelector("span"));
  expect(root.style.getPropertyValue("--hover-duration")).toBe("50ms");

  hover(first, document.body);
  expect(root.style.getPropertyValue("--hover-duration")).toBe("0s");
  expect(root.querySelectorAll("a")).toHaveLength(3);
  expect(first.getAttribute("href")).toBe("/first");
});

it("continues across row gaps but resets after leaving the list", () => {
  const { root, first, second } = mount();
  hover(first);
  hover(second, root);
  expect(root.style.getPropertyValue("--hover-duration")).toBe("50ms");
  root.dispatchEvent(new Event("pointerleave"));
  hover(first, root);
  expect(root.style.getPropertyValue("--hover-duration")).toBe("0s");
});

it("highlights the full-width resource button without its secondary UI", () => {
  const { root, first } = mount();
  const row = root.querySelector<HTMLElement>(".resource-row")!;
  const main = row.querySelector(".resource-main")!;
  vi.spyOn(main, "getBoundingClientRect").mockReturnValue(new DOMRect(100, 300, 500, 60));
  hover(first);
  hover(main.querySelector("span")!, first);
  expect(root.style.getPropertyValue("--hover-x")).toBe("0px");
  expect(root.style.getPropertyValue("--hover-y")).toBe("100px");
  expect(root.style.getPropertyValue("--hover-width")).toBe("500px");
  expect(root.style.getPropertyValue("--hover-height")).toBe("60px");
  expect(root.style.getPropertyValue("--hover-duration")).toBe("50ms");
  const style = root.getAttribute("style");
  hover(row.querySelector(".resource-action")!, main);
  expect(root.getAttribute("style")).toBe(style);
});

it("highlights an expanded folder heading and its nested resource independently", () => {
  const { root } = mount();
  const folder = root.querySelector('.resource-main[aria-expanded="true"]')!;
  const nested = root.querySelector(".resource-row .resource-row .resource-main")!;
  vi.spyOn(folder, "getBoundingClientRect").mockReturnValue(new DOMRect(100, 310, 500, 60));
  vi.spyOn(nested, "getBoundingClientRect").mockReturnValue(new DOMRect(135, 370, 430, 60));
  hover(folder);
  expect(root.style.getPropertyValue("--hover-y")).toBe("110px");
  expect(root.style.getPropertyValue("--hover-height")).toBe("60px");
  folder.setAttribute("aria-expanded", "false");
  hover(folder);
  expect(root.style.getPropertyValue("--hover-height")).toBe("60px");
  folder.setAttribute("aria-expanded", "true");
  hover(nested, folder);
  expect(root.style.getPropertyValue("--hover-y")).toBe("170px");
  expect(root.style.getPropertyValue("--hover-height")).toBe("60px");
});

it("ignores touch input, unavailable rows, disabled controls, and secondary actions", () => {
  const { root, first, disabled } = mount();
  hover(first, null, "touch");
  hover(disabled);
  hover(root.querySelector(".item-link")!);
  hover(root.querySelector(".resource-main:disabled")!);
  hover(root.querySelector(".resource-action")!);
  expect(root.getAttribute("style")).toBeNull();
});

it("remeasures the hovered link without animating when the list resizes and disconnects", () => {
  const observe = vi.fn();
  const disconnect = vi.fn();
  let resize: (() => void) | undefined;
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: () => void) {
        resize = callback;
      }
      observe = observe;
      disconnect = disconnect;
    },
  );
  const { root, first, second } = mount();
  hover(first);
  hover(second, first);
  vi.spyOn(root, "querySelector").mockReturnValue(second);
  vi.mocked(second.getBoundingClientRect).mockReturnValue(new DOMRect(100, 300, 250, 80));
  resize?.();
  expect(observe).toHaveBeenCalledWith(root);
  expect(root.style.getPropertyValue("--hover-x")).toBe("0px");
  expect(root.style.getPropertyValue("--hover-y")).toBe("100px");
  expect(root.style.getPropertyValue("--hover-width")).toBe("250px");
  expect(root.style.getPropertyValue("--hover-height")).toBe("80px");
  expect(root.style.getPropertyValue("--hover-duration")).toBe("0s");
  dispose?.();
  dispose = undefined;
  expect(disconnect).toHaveBeenCalledOnce();
});
