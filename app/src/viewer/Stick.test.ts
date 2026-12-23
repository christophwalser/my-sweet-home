// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { expect, test, vi } from "vitest";
import Stick from "./Stick";
import { fingersOfTheirOwn } from "./touch";

test("pushing the stick does not turn the view that another finger holds", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  Element.prototype.setPointerCapture = () => {};
  Element.prototype.releasePointerCapture = () => {};
  const moved = vi.fn();
  const root = createRoot(document.body.appendChild(document.createElement("div")));
  await act(async () =>
    root.render(
      createElement(
        "div",
        fingersOfTheirOwn,
        createElement("canvas"),
        createElement("nav"),
        createElement(Stick, { label: "stick", onMove: moved }),
      ),
    ),
  );
  const find = (selector: string) => document.querySelector(selector) as HTMLElement;
  const canvas = find("canvas");
  Object.defineProperty(canvas, "clientHeight", { value: 700 });
  const camera = new THREE.PerspectiveCamera();
  camera.position.set(0, 500, 1000);
  const controls = new OrbitControls(camera, canvas);
  controls.update();
  const send = (el: HTMLElement, type: string, pointerId: number, x: number, y: number) =>
    act(async () => {
      const at = { clientX: x, clientY: y, pageX: x, pageY: y };
      const e = new Event(type, { bubbles: true, cancelable: true });
      el.dispatchEvent(Object.assign(e, { pointerId, pointerType: "touch", button: 0, ...at }));
    });
  await send(canvas, "pointerdown", 1, 100, 300);
  await send(canvas, "pointermove", 1, 101, 300);
  await send(find(".viewer-stick"), "pointerdown", 2, 10, 10);
  await send(find("nav"), "pointerdown", 3, 200, 690);
  const before = controls.getAzimuthalAngle();
  await send(find(".viewer-stick"), "pointermove", 2, 40, 30);
  await send(find("nav"), "pointermove", 3, 250, 690);
  expect(controls.getAzimuthalAngle()).toBe(before);
  expect(moved.mock.lastCall?.[1]).toBeGreaterThan(0);
  // The finger on the view goes on turning it
  await send(canvas, "pointermove", 1, 140, 300);
  expect(controls.getAzimuthalAngle()).not.toBe(before);
  await act(async () => root.unmount());
});
