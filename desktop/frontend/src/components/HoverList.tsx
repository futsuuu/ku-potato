import { onSettled } from "solid-js";
import type { JSX } from "@solidjs/web";

const targetSelector = 'a.linked-item[href]:not([aria-disabled="true"]), .resource-main:enabled';

function findItem(root: HTMLElement, target: EventTarget | null) {
  const control = target instanceof Element ? target.closest<HTMLElement>(targetSelector) : null;
  const item = control?.closest<HTMLElement>(".resource-row") ?? control;
  return item && root.contains(item) ? item : null;
}

function moveHighlight(root: HTMLElement, item: HTMLElement, animate: boolean) {
  const bounds = root.getBoundingClientRect();
  const target = item.getBoundingClientRect();
  root.style.setProperty("--hover-x", `${target.left - bounds.left}px`);
  root.style.setProperty("--hover-y", `${target.top - bounds.top}px`);
  root.style.setProperty("--hover-width", `${target.width}px`);
  root.style.setProperty("--hover-height", `${target.height}px`);
  root.style.setProperty("--hover-duration", animate ? "50ms" : "0s");
}

export default function HoverList(props: { children: JSX.Element }) {
  let root: HTMLDivElement | undefined;
  onSettled(() => {
    if (!root || typeof ResizeObserver === "undefined") return;
    const element = root;
    const observer = new ResizeObserver(() => {
      const item = findItem(element, element.querySelector(`:is(${targetSelector}):hover`));
      if (item) moveHighlight(element, item, false);
    });
    observer.observe(element);
    return () => observer.disconnect();
  });
  return (
    <div
      ref={(element) => (root = element)}
      class="hover-list"
      onPointerLeave={(event) => event.currentTarget.style.removeProperty("--hover-width")}
      onPointerOver={(event) => {
        if (event.pointerType === "touch") return;
        const item = findItem(event.currentTarget, event.target);
        const previous = findItem(event.currentTarget, event.relatedTarget);
        if (!item || item === previous) return;
        const fromInside =
          event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget);
        moveHighlight(
          event.currentTarget,
          item,
          fromInside && !!event.currentTarget.style.getPropertyValue("--hover-width"),
        );
      }}
    >
      {props.children}
    </div>
  );
}
