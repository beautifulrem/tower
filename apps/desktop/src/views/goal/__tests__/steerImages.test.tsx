import { fireEvent, render, screen } from "@solidjs/testing-library";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

const toast = vi.hoisted(() => vi.fn());
vi.mock("../../../data/store", () => ({ state: { settings: { language: "en" } }, toast, act: async <T,>(fn: () => Promise<T>) => fn() }));
const { SteerBox } = await import("../SteerBox");

const MB = 1048576;
const image = (name: string, type: string, size: number) => {
  const magic = type === "image/png" ? [0x89, 0x50, 0x4e, 0x47] : [0x47, 0x49, 0x46, 0x38];
  return new File([new Uint8Array(magic), new Uint8Array(size - magic.length)], name, { type });
};
const files = [image("wave.gif", "image/gif", 2000), image("huge.png", "image/png", 11 * MB), image("fine.png", "image/png", 9 * MB)];
/** What a paste or a drop brings: `files`, and `text` beside them if any. */
const transfer = (files: File[], text?: string) => ({
  files,
  items: [...files.map((f) => ({ kind: "file", type: f.type, getAsFile: () => f })), ...(text === undefined ? [] : [{ kind: "string", type: "text/plain", getAsFile: () => null }])],
});

const sentBytes: number[] = [];
beforeEach(() => {
  toast.mockClear();
  sentBytes.length = 0;
  // As `Supervisor::save_attachment` judges a picture, in its words.
  vi.mocked(invoke).mockImplementation((async (cmd: string, args: { name: string; dataBase64: string }) => {
    if (cmd !== "save_attachment") return null;
    const bytes = Math.floor((args.dataBase64.length * 3) / 4) - (args.dataBase64.match(/=+$/)?.[0].length ?? 0);
    sentBytes.push(bytes);
    if (bytes > 10 * MB) throw "Image attachment cannot exceed 10 MB";
    if (!args.dataBase64.startsWith("iVBORw")) throw "Only PNG, JPEG, or WebP image attachments are supported";
    return { id: args.name, name: args.name, mime: "image/png", path: args.name, size_bytes: bytes, created_at: 0 };
  }) as unknown as typeof invoke);
});

const box = () => screen.getAllByRole("textbox")[0];
const ways: Record<string, (c: HTMLElement) => void> = {
  pasted: () => fireEvent.paste(box(), { clipboardData: transfer(files) }),
  dropped: (c) => fireEvent.drop(c.querySelector(".steer-console")!, { dataTransfer: transfer(files) }),
  picked: (c) => fireEvent.change(c.querySelector('input[type="file"]')!, { target: { files } }),
};

describe("a picture for the agent", () => {
  it.each(Object.entries(ways))("%s: taken, or refused by name with the reason", async (_, bring) => {
    const { container } = render(() => <SteerBox id="G-1" running />);
    bring(container);
    await vi.waitFor(() => expect(container.querySelectorAll(".att-chip")).toHaveLength(1), { timeout: 5000 });
    expect(container.querySelector(".att-chip")!.textContent).toContain("fine.png");
    expect(toast.mock.calls).toEqual([
      ["error", "wave.gif: Only PNG, JPEG, or WebP image attachments are supported"],
      ["error", "huge.png: Image attachment cannot exceed 10 MB"],
    ]);
    // No more of a file than it takes to see that it is too big.
    expect(Math.max(...sentBytes)).toBe(10 * MB + 1);
  });

  it("text copied with a picture Tower cannot take is pasted as text", () => {
    render(() => <SteerBox id="G-1" running />);
    const pasted = (files: File[], text?: string) => fireEvent.paste(box(), { clipboardData: transfer(files, text) });
    expect(pasted([image("cells.tiff", "image/tiff", 100)], "a table"), "left to the box").toBe(true);
    expect(pasted([image("cells.tiff", "image/tiff", 100)]), "a picture alone is Tower's").toBe(false);
    expect(pasted([image("cells.png", "image/png", 100)], "a table")).toBe(false);
  });
});
